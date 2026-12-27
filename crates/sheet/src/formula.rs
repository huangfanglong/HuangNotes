//! Formulas: from the typed text to a tree, which `evaluate` then works out.

use crate::address::Range;
use crate::evaluate::{Node, Scope};
use crate::functions::{Definition, find};
use crate::lexer::{Kind, Mark, Operator, Reference, Token, tokenize};
use crate::values::{CellError, ErrorCode, Plain, Value, wrong};

#[derive(Clone, Debug)]
pub struct Formula {
    root: Node,
    /// Everything the result depends on.
    pub inputs: Vec<Range>,
    /// Changes with the date even if no cell does.
    pub daily: bool,
}

impl Formula {
    /// `text` starts with the equals sign. What can't be read becomes a formula that gives an error.
    pub fn read(text: &str) -> Self {
        let parsed = tokenize(text).and_then(|tokens| Parser { tokens, ..Parser::default() }.formula());
        parsed.unwrap_or_else(|error| Self { root: Node::Value(Err(error)), inputs: Vec::new(), daily: false })
    }

    pub fn value(&self, scope: &dyn Scope) -> Value {
        self.root.evaluate(scope)
    }
}

/// From weak to strong. As in Excel, a sign binds tighter still: -2^2 is 4.
const LEVELS: [&[Operator]; 5] = [
    &[Operator::Equal, Operator::Unequal, Operator::Less, Operator::Greater, Operator::AtMost, Operator::AtLeast],
    &[Operator::Join],
    &[Operator::Add, Operator::Subtract],
    &[Operator::Multiply, Operator::Divide],
    &[Operator::Power],
];

/// Deep enough for any written formula, shallow enough for the call stack.
const DEEPEST: usize = 100;

#[derive(Default)]
struct Parser {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
    inputs: Vec<Range>,
    daily: bool,
}

type Read<T> = Result<T, CellError>;

impl Parser {
    fn formula(mut self) -> Read<Formula> {
        let root = self.level(0)?;
        match self.mark() {
            Some(Mark::Close) => Err(wrong("The formula closes a parenthesis it never opened.")),
            _ if self.at < self.tokens.len() => {
                Err(wrong("An operator such as + is missing between two parts of the formula."))
            }
            _ => Ok(Formula { root, inputs: self.inputs, daily: self.daily }),
        }
    }

    /// The mark that comes next, if it is one.
    fn mark(&self) -> Option<Mark> {
        match self.tokens.get(self.at)?.kind {
            Kind::Mark(mark) => Some(mark),
            _ => None,
        }
    }

    fn take(&mut self, wanted: &[Mark]) -> bool {
        let found = self.mark().is_some_and(|mark| wanted.contains(&mark));
        self.at += usize::from(found);
        found
    }

    fn operator(&mut self, wanted: &[Operator]) -> Option<Operator> {
        match self.mark() {
            Some(Mark::Operator(operator)) if wanted.contains(&operator) => {
                self.at += 1;
                Some(operator)
            }
            _ => None,
        }
    }

    /// Everything that binds at least as strongly as this level, the strongest first.
    fn level(&mut self, weakest: usize) -> Read<Node> {
        let mut node = self.signed()?;
        for level in (weakest..LEVELS.len()).rev() {
            let mut rest = Vec::new();
            while let Some(operator) = self.operator(LEVELS[level]) {
                rest.push((operator, self.level(level + 1)?));
            }
            if !rest.is_empty() {
                node = Node::Chain { first: Box::new(node), rest };
            }
        }
        Ok(node)
    }

    fn signed(&mut self) -> Read<Node> {
        let mut signs = 0;
        while let Some(sign) = self.operator(&[Operator::Subtract, Operator::Add]) {
            signs += usize::from(sign == Operator::Subtract);
        }
        let mut node = self.part()?;
        let mut times = 0;
        while self.take(&[Mark::Percent]) {
            times += 1;
        }
        if signs > DEEPEST || times > DEEPEST {
            return Err(wrong("The formula has too many signs in a row."));
        }
        if times > 0 {
            node = Node::Percent { of: Box::new(node), times };
        }
        if signs > 0 {
            node = Node::Negate { of: Box::new(node), times: signs };
        }
        Ok(node)
    }

    fn part(&mut self) -> Read<Node> {
        let token = self.tokens.get(self.at).ok_or_else(|| wrong("The formula stops too early."))?;
        let kind = token.kind.clone();
        self.at += 1;
        Ok(match kind {
            Kind::Number(n) => Node::Value(Ok(n.into())),
            Kind::Text(text) => Node::Value(Ok(text.into())),
            Kind::Error(code) => Node::Value(Err(CellError::known(code))),
            Kind::Reference(reference) => self.reference(&reference),
            Kind::Name(name) => self.name(&name)?,
            Kind::Mark(Mark::Open) => {
                let inside = self.inside(|parser| parser.level(0))?;
                self.close()?;
                inside
            }
            Kind::Mark(mark) => return Err(wrong(format!("Something is missing before “{}”.", mark.text()))),
        })
    }

    fn inside<T>(&mut self, read: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return Err(wrong("The formula is nested too deeply."));
        }
        let result = read(self);
        self.depth -= 1;
        result
    }

    /// As in Excel, parentheses at the very end may be left open.
    fn close(&mut self) -> Read<()> {
        if self.at < self.tokens.len() && !self.take(&[Mark::Close]) {
            return Err(wrong("An operator, a comma or a closing parenthesis is missing."));
        }
        Ok(())
    }

    fn reference(&mut self, reference: &Reference) -> Node {
        if !reference.in_sheet() {
            return Node::Value(Err(CellError::known(ErrorCode::Reference)));
        }
        let range = reference.range();
        self.inputs.push(range);
        Node::Range(range)
    }

    fn name(&mut self, name: &str) -> Read<Node> {
        let truth = match name {
            "TRUE" => Some(true),
            "FALSE" => Some(false),
            _ => None,
        };
        let known = find(name);
        let unknown = |reason: String| Ok(Node::Value(Err(CellError::new(ErrorCode::Name, reason))));
        if !self.take(&[Mark::Open]) {
            return match (truth, known) {
                (Some(truth), _) => Ok(Node::Value(Ok(truth.into()))),
                (_, Some(_)) => unknown(format!("{name} needs parentheses after it.")),
                _ => unknown(format!("There is no cell or function called {name}.")),
            };
        }
        let mut args = self.inside(Self::args)?;
        if let Some(truth) = truth.filter(|_| args.is_empty()) {
            return Ok(Node::Value(Ok(truth.into())));
        }
        let Some(Definition { min, max, run }) = known else {
            return unknown(format!("There is no function called {name}."));
        };
        if !(min..=max).contains(&args.len()) {
            let reason = format!("{name} was given {} values, and takes {}.", args.len(), counted(min, max));
            return Ok(Node::Value(Err(wrong(reason))));
        }
        self.daily |= name == "TODAY";
        if matches!(name, "SUMIF" | "AVERAGEIF") {
            self.stretch(&mut args);
        }
        Ok(Node::Call { run, args })
    }

    fn args(&mut self) -> Read<Vec<Node>> {
        let mut args = Vec::new();
        if self.take(&[Mark::Close]) {
            return Ok(args);
        }
        loop {
            args.push(self.argument()?);
            if !self.take(&[Mark::Comma, Mark::Semicolon]) {
                break;
            }
        }
        self.close()?;
        Ok(args)
    }

    fn argument(&mut self) -> Read<Node> {
        let ends = matches!(self.mark(), Some(Mark::Comma | Mark::Semicolon | Mark::Close));
        if ends || self.at >= self.tokens.len() { Ok(Node::Value(Ok(Plain::Blank))) } else { self.level(0) }
    }

    /// The range to add up takes the size of the range that is tested, even if only its corner was given.
    fn stretch(&mut self, args: &mut [Node]) {
        if let [Node::Range(tested), _, Node::Range(added)] = args {
            added.bottom = added.top + tested.height() - 1;
            added.right = added.left + tested.width() - 1;
            self.inputs.push(*added);
        }
    }
}

fn counted(min: usize, max: usize) -> String {
    match max {
        0 => "none".into(),
        _ if min == max => min.to_string(),
        100.. => format!("at least {min}"),
        _ => format!("{min} to {max}"),
    }
}

#[cfg(test)]
mod tests;
