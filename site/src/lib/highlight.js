const pattern =
  /(\/\/.*|#.*)|("(?:\\.|[^"\\])*")|\b(fn|mod|impl|pub|struct|use|for|in|let|const|export|type|from|import|with|as|true|false)\b|(\b\d+(?:\.\d+)?\b)|(\b[A-Z]\w*|f64|str)|(\b\w+!?(?=\())|(\b\w+(?=:|\s*=))/g;
const kinds = ['comment', 'string', 'keyword', 'number', 'type', 'function', 'property'];

// Split a line into [text, kind]. Plain text has no kind.
export function tokenize(text) {
  const parts = [];
  let offset = 0;
  for (const match of text.matchAll(pattern)) {
    if (match.index > offset) parts.push([text.slice(offset, match.index)]);
    parts.push([match[0], kinds[match.slice(1).findIndex((group) => group != null)]]);
    offset = match.index + match[0].length;
  }
  if (offset < text.length) parts.push([text.slice(offset)]);
  return parts;
}
