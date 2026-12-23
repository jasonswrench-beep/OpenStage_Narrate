/** Compares a book's manifest as an older version saved it with the same book in a newer one. Everything the older one
 * holds must be in the newer one with the same value (`lost` lists what is not); fields only the newer one has are
 * listed in `added`. Numbers may differ in their last digit: reading a decimal back can move it (serde_json without
 * float_roundtrip), and the program compares none of them. */
export function compareBooks(a, b, path = "", lost = [], added = []) {
  if (a && b && typeof a === "object" && typeof b === "object") {
    for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) {
      const p = path ? `${path}.${Array.isArray(a) ? "*" : k}` : k;
      if (!(k in b)) lost.push(p);
      else if (!(k in a)) added.push(p);
      else compareBooks(a[k], b[k], p, lost, added);
    }
  } else if (typeof a === "number" && typeof b === "number" && Math.abs(a - b) <= 1e-12 * Math.abs(a)) {
    // The same number.
  } else if (a !== b) lost.push(`${path} (${JSON.stringify(a)} is now ${JSON.stringify(b)})`);
  return { lost: [...new Set(lost)], added: [...new Set(added)] };
}
