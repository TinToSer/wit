export type SyntaxKind = 'plain' | 'kw' | 'str' | 'num' | 'cmt' | 'type' | 'fn' | 'attr';

export interface HighlightSegment {
  text: string;
  kind: SyntaxKind;
}

const KW_COMMON = new Set([
  'if', 'else', 'for', 'while', 'loop', 'match', 'switch', 'case', 'default', 'break', 'continue',
  'return', 'try', 'catch', 'finally', 'throw', 'async', 'await', 'yield', 'in', 'of', 'as', 'is',
  'true', 'false', 'null', 'nil', 'None', 'Some', 'Ok', 'Err', 'undefined', 'void', 'new', 'delete',
  'import', 'export', 'from', 'default', 'use', 'mod', 'pub', 'crate', 'super', 'self', 'Self',
  'fn', 'function', 'def', 'func', 'class', 'struct', 'enum', 'trait', 'impl', 'interface', 'type',
  'let', 'const', 'var', 'mut', 'static', 'ref', 'where', 'move', 'unsafe', 'extern', 'package',
  'defer', 'go', 'chan', 'select', 'range', 'map', 'with', 'lambda', 'pass', 'raise', 'elif', 'and',
  'or', 'not', 'SELECT', 'FROM', 'WHERE', 'INSERT', 'INTO', 'UPDATE', 'DELETE', 'CREATE', 'TABLE',
  'DROP', 'ALTER', 'JOIN', 'LEFT', 'RIGHT', 'ORDER', 'GROUP', 'BY', 'LIMIT', 'VALUES', 'SET',
]);

const COMMENT_HASH_EXTS = new Set(['py', 'sh', 'bash', 'zsh', 'yaml', 'yml', 'toml', 'rb', 'ps1', 'dockerfile']);

export function tokenizeLine(line: string, filePath: string): HighlightSegment[] {
  if (!line || line.length > 1500) {
    return [{ text: line, kind: 'plain' }];
  }

  const ext = filePath.split('.').pop()?.toLowerCase() ?? '';
  const hashComments = COMMENT_HASH_EXTS.has(ext);
  const segs: HighlightSegment[] = [];
  const push = (text: string, kind: SyntaxKind) => {
    if (!text) return;
    const prev = segs[segs.length - 1];
    if (prev && prev.kind === kind) prev.text += text;
    else segs.push({ text, kind });
  };

  let i = 0;
  const n = line.length;

  while (i < n) {
    const ch = line[i];
    const next = line[i + 1] ?? '';

    // Line comments
    if ((ch === '/' && next === '/') || (hashComments && ch === '#') || (ext === 'sql' && ch === '-' && next === '-')) {
      push(line.slice(i), 'cmt');
      break;
    }

    // Block comment inline
    if (ch === '/' && next === '*') {
      const end = line.indexOf('*/', i + 2);
      if (end >= 0) {
        push(line.slice(i, end + 2), 'cmt');
        i = end + 2;
      } else {
        push(line.slice(i), 'cmt');
        break;
      }
      continue;
    }

    // Rust attributes / decorators
    if ((ch === '@' && /[A-Za-z_]/.test(next)) || (ch === '#' && next === '[')) {
      let j = i + 1;
      if (ch === '#') {
        const close = line.indexOf(']', j);
        j = close >= 0 ? close + 1 : n;
      } else {
        while (j < n && /[A-Za-z0-9_.]/.test(line[j])) j++;
      }
      push(line.slice(i, j), 'attr');
      i = j;
      continue;
    }

    // Strings
    if (ch === '"' || ch === "'" || ch === '`') {
      let j = i + 1;
      while (j < n) {
        if (line[j] === '\\') {
          j += 2;
          continue;
        }
        if (line[j] === ch) {
          j++;
          break;
        }
        j++;
      }
      push(line.slice(i, j), 'str');
      i = j;
      continue;
    }

    // Numbers
    if (/[0-9]/.test(ch) && (i === 0 || !/[A-Za-z0-9_$]/.test(line[i - 1]))) {
      let j = i + 1;
      while (j < n && /[0-9a-fA-FxXoObB._]/.test(line[j])) j++;
      push(line.slice(i, j), 'num');
      i = j;
      continue;
    }

    // Identifiers, keywords, types, function calls
    if (/[A-Za-z_$]/.test(ch)) {
      let j = i + 1;
      while (j < n && /[A-Za-z0-9_$]/.test(line[j])) j++;
      const word = line.slice(i, j);
      if (KW_COMMON.has(word)) {
        push(word, 'kw');
      } else if (/^[A-Z][A-Za-z0-9_]*$/.test(word) && word.length > 1) {
        push(word, 'type');
      } else if (line[j] === '(' || line[j] === '!') {
        push(word, 'fn');
      } else {
        push(word, 'plain');
      }
      i = j;
      continue;
    }

    push(ch, 'plain');
    i++;
  }

  return segs;
}

export function syntaxClass(kind: SyntaxKind): string {
  switch (kind) {
    case 'kw':
      return 'text-violet-600 dark:text-violet-400 font-medium';
    case 'str':
      return 'text-emerald-700 dark:text-emerald-300';
    case 'num':
      return 'text-amber-700 dark:text-amber-300';
    case 'cmt':
      return 'text-text-3 italic';
    case 'type':
      return 'text-sky-700 dark:text-sky-300';
    case 'fn':
      return 'text-blue-700 dark:text-cyan-300';
    case 'attr':
      return 'text-pink-700 dark:text-pink-400';
    default:
      return '';
  }
}
