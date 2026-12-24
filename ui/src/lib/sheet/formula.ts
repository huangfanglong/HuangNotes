/** Formulas: from the typed text to a tree, and from the tree to a value. */
import { height, width, type Range } from './address';
import { evaluate, type Node, type Operator, type Scope } from './evaluate';
import { FUNCTIONS } from './functions';
import { inSheet, rangeOf, tokenize, type Reference, type Token } from './lexer';
import { CIRCLE, CellError, DELETED, NOTHING, ZERO, wrong, type ErrorCode, type Value } from './values';

export { isFormula } from './lexer';
export type { Scope } from './evaluate';

export interface Formula {
  root: Node;
  /** Everything the result depends on. */
  inputs: Range[];
  /** Changes with the date even if no cell does. */
  daily: boolean;
}

/** `text` starts with the equals sign. What can't be read becomes a formula that gives an error. */
export function parseFormula(text: string): Formula {
  try {
    return new Parser(tokenize(text)).formula();
  } catch (e) {
    if (e instanceof CellError) return { root: { kind: 'value', value: e }, inputs: [], daily: false };
    throw e;
  }
}

export function calculate(formula: Formula, scope: Scope): Value {
  try {
    return evaluate(formula.root, scope);
  } catch (e) {
    if (e instanceof CellError) return e;
    throw e;
  }
}

/** From weak to strong. As in Excel, a sign binds tighter still: -2^2 is 4. */
const LEVELS: Operator[][] = [['=', '<>', '<', '>', '<=', '>='], ['&'], ['+', '-'], ['*', '/'], ['^']];

/** Deep enough for any written formula, shallow enough for the call stack. */
const DEEPEST = 100;

const TYPED_ERRORS: Record<ErrorCode, CellError> = {
  '#REF!': DELETED,
  '#NAME?': new CellError('#NAME?', "The formula uses a name that isn't known."),
  '#VALUE!': wrong('The formula contains an error.'),
  '#DIV/0!': ZERO,
  '#N/A': NOTHING,
  '#CYCLE!': CIRCLE,
};

class Parser {
  #tokens: Token[];
  #at = 0;
  #depth = 0;
  #inputs: Range[] = [];
  #daily = false;

  constructor(tokens: Token[]) {
    this.#tokens = tokens;
  }

  formula(): Formula {
    const root = this.#level(0);
    const extra = this.#tokens[this.#at];
    if (extra?.kind === 'mark' && extra.mark === ')') throw wrong('The formula closes a parenthesis it never opened.');
    if (extra) throw wrong('An operator such as + is missing between two parts of the formula.');
    return { root, inputs: this.#inputs, daily: this.#daily };
  }

  #take<M extends string>(marks: readonly M[]): M | null {
    const token = this.#tokens[this.#at];
    if (token?.kind !== 'mark' || !marks.includes(token.mark as M)) return null;
    this.#at++;
    return token.mark as M;
  }

  #level(level: number): Node {
    const marks = LEVELS[level];
    if (!marks) return this.#signed();
    const first = this.#level(level + 1);
    const rest: { op: Operator; node: Node }[] = [];
    for (let op; (op = this.#take(marks)); ) rest.push({ op, node: this.#level(level + 1) });
    return rest.length ? { kind: 'chain', first, rest } : first;
  }

  #signed(): Node {
    let signs = 0;
    for (let sign; (sign = this.#take(['-', '+'])); ) if (sign === '-') signs++;
    let node = this.#part();
    let times = 0;
    while (this.#take(['%'])) times++;
    if (signs > DEEPEST || times > DEEPEST) throw wrong('The formula has too many signs in a row.');
    if (times) node = { kind: 'percent', of: node, times };
    // Two signs aren't dropped: --A1 is a common way to turn TRUE into 1.
    for (; signs; signs--) node = { kind: 'negate', of: node };
    return node;
  }

  #part(): Node {
    const token = this.#tokens[this.#at++];
    switch (token?.kind) {
      case 'number':
      case 'text':
        return { kind: 'value', value: token.value };
      case 'error':
        return { kind: 'value', value: TYPED_ERRORS[token.code] };
      case 'reference':
        return this.#reference(token.reference);
      case 'name':
        return this.#name(token.name);
      case 'mark':
        if (token.mark === '(') {
          const inside = this.#inside(() => this.#level(0));
          this.#close();
          return inside;
        }
        throw wrong(`Something is missing before “${token.mark}”.`);
    }
    throw wrong('The formula stops too early.');
  }

  #inside<T>(read: () => T): T {
    if (++this.#depth > DEEPEST) throw wrong('The formula is nested too deeply.');
    const result = read();
    this.#depth--;
    return result;
  }

  /** As in Excel, parentheses at the very end may be left open. */
  #close(): void {
    if (this.#at < this.#tokens.length && !this.#take([')'])) {
      throw wrong('An operator, a comma or a closing parenthesis is missing.');
    }
  }

  #reference(reference: Reference): Node {
    if (!inSheet(reference)) return { kind: 'value', value: DELETED };
    const range = rangeOf(reference);
    this.#inputs.push(range);
    return { kind: 'range', range };
  }

  #name(name: string): Node {
    if (!this.#take(['('])) {
      if (name === 'TRUE' || name === 'FALSE') return { kind: 'value', value: name === 'TRUE' };
      const hint = FUNCTIONS.has(name) ? `${name} needs parentheses after it.` : `There is no cell or function called ${name}.`;
      return { kind: 'value', value: new CellError('#NAME?', hint) };
    }
    const args = this.#inside(() => this.#args());
    if ((name === 'TRUE' || name === 'FALSE') && !args.length) return { kind: 'value', value: name === 'TRUE' };
    const known = FUNCTIONS.get(name);
    if (!known) return { kind: 'value', value: new CellError('#NAME?', `There is no function called ${name}.`) };
    if (args.length < known.min || args.length > known.max) {
      return { kind: 'value', value: wrong(`${name} was given ${args.length} values, and takes ${counted(known)}.`) };
    }
    if (name === 'TODAY') this.#daily = true;
    if (name === 'SUMIF' || name === 'AVERAGEIF') this.#stretch(args);
    return { kind: 'call', run: known.run, args };
  }

  #args(): Node[] {
    const args: Node[] = [];
    if (this.#take([')'])) return args;
    do args.push(this.#argument());
    while (this.#take([',', ';']));
    this.#close();
    return args;
  }

  #argument(): Node {
    const next = this.#tokens[this.#at];
    const empty = !next || (next.kind === 'mark' && [',', ';', ')'].includes(next.mark));
    return empty ? { kind: 'value', value: null } : this.#level(0);
  }

  /** The range to add up takes the size of the range that is tested, even if only its corner was given. */
  #stretch(args: Node[]): void {
    const [tested, , added] = args;
    if (tested?.kind !== 'range' || added?.kind !== 'range') return;
    const { top, left } = added.range;
    const range = {
      top,
      left,
      bottom: top + height(tested.range) - 1,
      right: left + width(tested.range) - 1,
    };
    args[2] = { kind: 'range', range };
    this.#inputs.push(range);
  }
}

function counted({ min, max }: { min: number; max: number }): string {
  if (max === 0) return 'none';
  if (min === max) return String(min);
  return max > 99 ? `at least ${min}` : `${min} to ${max}`;
}
