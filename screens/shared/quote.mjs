// Puts text into a shell command so that it stays text. Names of files come from other people, so everything here has to hold in any login shell.
// A quote mark and a backslash go between double quotes. The usual '\'' is not enough: the fish shell reads \' inside single quotes as a quote mark, and the rest of the name would run.
export const quote = s => `'${String(s).replace(/['\\]/g, c => (c === "'" ? `'"'"'` : `'"\\\\"'`))}'`;
// Characters a terminal takes for pressed keys, such as Ctrl-C and Return. Quotes do not help against those.
export const hasKeys = s => /[\x00-\x1f\x7f-\x9f]/.test(s);
