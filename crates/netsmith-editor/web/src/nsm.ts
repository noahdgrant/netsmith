// The `.nsm` language for the editor: a tokenizer written from the spec (docs/spec) and the
// lexer and parser in crates/netsmith-syntax, and the CodeMirror language that uses it.

import { StreamLanguage, HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { tags as t } from '@lezer/highlight';

export type Kind =
  | 'comment'
  | 'doc'
  | 'string'
  | 'number'
  | 'keyword'
  | 'type'
  | 'member'
  | 'namespace'
  | 'name'
  | 'quoted'
  | 'operator'
  | 'punct'
  | 'error';

export interface Token {
  from: number;
  to: number;
  kind: Kind;
}

/**
 * The language reserves few words: to its lexer every word is a name, and its parser reads a word as a keyword only
 * where its place says so (crates/netsmith-syntax/src/lib.rs, "Words"). After a dot every word is a member. These are
 * the places the editor follows, each for one line.
 */

/** The words that begin a definition at the start of a line, before its name. `enclosure` is the physical file's. */
const DEFINITION_WORDS = new Set(['part', 'interface', 'generic', 'module', 'board', 'system', 'enum', 'fn', 'import', 'enclosure']);

/** The words that begin a statement at the start of a line, before what the statement takes. */
const STATEMENT_WORDS = new Set(['check', 'accept', 'if', 'match', 'for', 'case', 'unused', 'pins', 'order', 'offer', 'dc', 'support']);
const STATEMENT_FOLLOW = /^[ \t({"]/u;

/** The words that are operators, literals or the words that end an operand wherever they stand, except after a dot. */
const EXPRESSION_WORDS = new Set([
  'and', 'or', 'not', 'in', 'else', 'if', 'then', 'match', 'true', 'false',
  'provides', 'own', 'optional', 'except', 'where', 'from', 'on', 'over', 'source',
]);

/** A curve begins with `steps` or `linear` only before `{`. */
const CURVE_WORDS = new Set(['steps', 'linear']);

/** The severities of a check, after its `else`. */
const SEVERITIES = new Set(['error', 'warning', 'note']);

/** The facts at the end of a pin row, on a line that starts with the pin's member. */
const PIN_FACTS = new Set(['may_float', 'must_join', 'abs_min', 'abs_max']);

/** The words that start a definition or a statement, which the editor offers at the start of a line. */
export const KEYWORDS = new Set([...DEFINITION_WORDS, ...STATEMENT_WORDS]);

// Longest spellings first, as the lexer reads them.
const OPERATORS = ['~>', '&=', '?=', '==', '!=', '>=', '<=', '=>', '+/-', '..', '::', '~', '+', '-', '*', '/', '^', '=', '>', '<'];

const isDigit = (c: string) => c >= '0' && c <= '9';
const isWordStart = (c: string) => /[\p{L}_]/u.test(c);
const isWord = (c: string) => /[\p{L}\p{N}_]/u.test(c);

/** The tokens of one line, as ranges of the line. Nothing in the language spans lines. */
export function tokenize(line: string): Token[] {
  const out: Token[] = [];
  let i = 0;
  // Whether the next word is a member, because a dot came just before it.
  let afterDot = false;
  const push = (from: number, to: number, kind: Kind) => out.push({ from, to, kind });
  while (i < line.length) {
    const c = line[i];
    if (c === ' ' || c === '\t' || c === '\r') {
      i++;
      continue;
    }
    if (c === '/' && line[i + 1] === '/') {
      const doc = (line[i + 2] === '/' && line[i + 3] !== '/') || line[i + 2] === '!';
      push(i, line.length, doc ? 'doc' : 'comment');
      return out;
    }
    if (c === '/' && line[i + 1] === '*') {
      // Block comments do not exist; the compiler says so.
      push(i, i + 2, 'error');
      i += 2;
      continue;
    }
    if (c === '"') {
      let j = i + 1;
      while (j < line.length && line[j] !== '"') j += line[j] === '\\' ? 2 : 1;
      push(i, Math.min(j + 1, line.length), j < line.length ? 'string' : 'error');
      i = j + 1;
      afterDot = false;
      continue;
    }
    if (c === "'") {
      const j = line.indexOf("'", i + 1);
      if (j < 0) {
        push(i, i + 1, 'error');
        i++;
      } else {
        push(i, j + 1, 'quoted');
        i = j + 1;
      }
      afterDot = false;
      continue;
    }
    if (isDigit(c)) {
      let j = i;
      if (c === '0' && /[xX]/.test(line[i + 1] ?? '') && /[0-9a-fA-F]/.test(line[i + 2] ?? '')) {
        j = i + 2;
        while (/[0-9a-fA-F]/.test(line[j] ?? '')) j++;
      } else {
        while (isDigit(line[j] ?? '')) j++;
        // A fraction needs a digit after the dot, so `1..5` stays a range.
        if (line[j] === '.' && isDigit(line[j + 1] ?? '')) {
          j++;
          while (isDigit(line[j] ?? '')) j++;
        }
        // An exponent needs digits, so `5eV` is five electron-volts.
        if (/[eE]/.test(line[j] ?? '')) {
          let k = j + 1;
          if (line[k] === '+' || line[k] === '-') k++;
          if (isDigit(line[k] ?? '')) {
            while (isDigit(line[k] ?? '')) k++;
            j = k;
          }
        }
        if (line[j] === '%') j++;
        else while (/\p{L}/u.test(line[j] ?? '')) j++;
      }
      push(i, j, 'number');
      i = j;
      afterDot = false;
      continue;
    }
    if (isWordStart(c)) {
      let j = i;
      while (j < line.length && isWord(line[j])) j++;
      const word = line.slice(i, j);
      let kind: Kind;
      const first = out.length > 0 ? line.slice(out[0].from, out[0].to) : null;
      const rest = line.slice(j);
      const prev = out.length > 0 ? line.slice(out[out.length - 1].from, out[out.length - 1].to) : null;
      if (afterDot) kind = 'member';
      else if (first === null && DEFINITION_WORDS.has(word) && /^[ \t]+[\p{L}_]/u.test(rest)) kind = 'keyword';
      else if (first === null && STATEMENT_WORDS.has(word) && STATEMENT_FOLLOW.test(rest)) kind = 'keyword';
      else if (EXPRESSION_WORDS.has(word)) kind = 'keyword';
      else if (CURVE_WORDS.has(word) && /^[ \t]*\{/.test(rest)) kind = 'keyword';
      else if (SEVERITIES.has(word) && prev === 'else') kind = 'keyword';
      else if (PIN_FACTS.has(word) && first === '.') kind = 'keyword';
      // `x` between a count and the type of a group: `4 x Capacitor`, `1..8 x Capacitor`, `.width x Pin`.
      else if (word === 'x' && out.length > 0 && /^[ \t]+\p{Lu}/u.test(rest) && ['number', 'member', 'name', 'operator'].includes(out[out.length - 1].kind)) kind = 'keyword';
      // A name before `::` is a module in a path (`std::parts`) unless it is capitalised, which
      // makes it a type: the enum of a variant, `AssemblyMode::Hand`.
      else if (line.slice(j, j + 2) === '::' && !/^\p{Lu}/u.test(word)) kind = 'namespace';
      else if (/^\p{Lu}/u.test(word)) kind = 'type';
      else kind = 'name';
      push(i, j, kind);
      i = j;
      afterDot = false;
      continue;
    }
    if (c === '.' && line[i + 1] !== '.') {
      // `.a` starts a member name and `a.b` continues a path: both are followed by one.
      push(i, i + 1, 'punct');
      i++;
      afterDot = true;
      continue;
    }
    const op = OPERATORS.find((o) => line.startsWith(o, i));
    if (op) {
      push(i, i + op.length, op === '::' ? 'punct' : 'operator');
      i += op.length;
      afterDot = false;
      continue;
    }
    if ('{}()[],;:'.includes(c)) {
      push(i, i + 1, 'punct');
      i++;
      afterDot = false;
      continue;
    }
    push(i, i + 1, 'error');
    i++;
  }
  return out;
}

interface LineState {
  tokens: Token[];
  next: number;
}

const TAG: Record<Kind, string | null> = {
  comment: 'comment',
  doc: 'docComment',
  string: 'string',
  number: 'number',
  keyword: 'keyword',
  type: 'typeName',
  member: 'propertyName',
  namespace: 'namespace',
  name: 'variableName',
  quoted: 'string',
  operator: 'operator',
  punct: 'punctuation',
  error: 'invalid',
};

export const nsmLanguage = StreamLanguage.define<LineState>({
  name: 'nsm',
  startState: () => ({ tokens: [], next: 0 }),
  token(stream, state) {
    if (stream.sol()) {
      state.tokens = tokenize(stream.string);
      state.next = 0;
    }
    const token = state.tokens[state.next];
    if (!token) {
      stream.skipToEnd();
      return null;
    }
    if (token.from > stream.pos) {
      stream.pos = token.from;
      return null;
    }
    state.next++;
    stream.pos = token.to;
    return TAG[token.kind];
  },
  languageData: {
    commentTokens: { line: '//' },
    closeBrackets: { brackets: ['(', '{', '"'] },
    indentOnInput: /^\s*\}$/,
  },
});

export const nsmHighlight = syntaxHighlighting(
  HighlightStyle.define([
    { tag: t.comment, color: 'var(--syn-comment)', fontStyle: 'var(--comment-style, normal)', fontFamily: 'var(--comment-family, inherit)' },
    { tag: t.docComment, color: 'var(--syn-doc)', fontStyle: 'var(--comment-style, normal)', fontFamily: 'var(--comment-family, inherit)' },
    { tag: t.string, color: 'var(--syn-string)' },
    { tag: t.number, color: 'var(--syn-number)' },
    { tag: t.keyword, color: 'var(--syn-keyword)', fontWeight: '600' },
    { tag: t.typeName, color: 'var(--syn-type)' },
    { tag: t.propertyName, color: 'var(--syn-property)' },
    { tag: t.namespace, color: 'var(--syn-namespace)' },
    { tag: t.variableName, color: 'var(--syn-variable)' },
    { tag: t.operator, color: 'var(--syn-operator)' },
    { tag: t.punctuation, color: 'var(--syn-punct)' },
    { tag: t.invalid, color: 'var(--syn-invalid)', textDecoration: 'underline wavy' },
  ]),
);
