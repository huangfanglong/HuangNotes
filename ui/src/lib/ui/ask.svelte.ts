/** Questions that need an answer before work goes on. AskHost draws them. */

interface Question {
  title: string;
  text?: string;
  action: string;
  danger?: boolean;
  /** Asks for a line of text, starting from this value. */
  value?: string;
  label?: string;
  /** Shows dots instead of the text. */
  secret?: boolean;
  resolve: (answer: string | null) => void;
}

export const question = $state<{ now: Question | null }>({ now: null });

export function confirm(options: Pick<Question, 'title' | 'text' | 'action' | 'danger'>): Promise<boolean> {
  return new Promise((resolve) => {
    question.now = { ...options, resolve: (answer) => resolve(answer !== null) };
  });
}

export function askText(options: Pick<Question, 'title' | 'text' | 'action' | 'value' | 'label' | 'secret'>): Promise<string | null> {
  return new Promise((resolve) => {
    question.now = { value: '', ...options, resolve };
  });
}
