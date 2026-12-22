/**
 * Removes all consecutive trailing occurrences of a single character in O(n) time
 * without regular-expression backtracking.
 */
export function trimTrailingChar(value: string, char: string): string {
  if (!char || value.length === 0) return value;
  const code = char.charCodeAt(0);
  let end = value.length;
  while (end > 0 && value.charCodeAt(end - 1) === code) {
    end -= 1;
  }
  return end === value.length ? value : value.slice(0, end);
}
