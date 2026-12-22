// Lyrics in Latin letters, worked out here with no network: Hindi and other Indian scripts,
// Korean, Cyrillic and Greek. The spelling is the everyday one people type ("zindagi",
// "saranghae"), not an academic one. Scripts that need a dictionary (Chinese, Japanese) or
// leave their vowels out (Arabic, Urdu) are left as they are. No imports, so the check can
// load it on its own.

const INDIC = /[\u0900-\u0d7f]/;
const HANGUL = /[\uac00-\ud7a3]/;
const CYRILLIC = /[\u0400-\u04ff]/;
const GREEK = /[\u0370-\u03ff\u1f00-\u1fff]/;

/** Whether some of the text can be written in Latin letters here. */
export const canRomanize = (text: string) =>
  INDIC.test(text) || HANGUL.test(text) || CYRILLIC.test(text) || GREEK.test(text);

/** The text in Latin letters. What is Latin already, or not supported, stays. */
export function romanize(text: string): string {
  if (!canRomanize(text)) return text;
  return text
    .normalize("NFC")
    .replace(/[\u0900-\u0d7f\u200c\u200d]+/g, indicWord)
    .replace(/[\uac00-\ud7a3]+/g, hangulWord)
    .replace(/[\u0400-\u04ff]+/g, cyrillicWord)
    .replace(/[\u0370-\u03ff\u1f00-\u1fff]+/g, greekWord);
}

// Indian scripts. Unicode lays their blocks out alike, 128 apart, so each is read as if it
// were Devanagari, with a few letters of its own.

const CONSONANTS: Record<number, string> = {
  0x15: "k", 0x16: "kh", 0x17: "g", 0x18: "gh", 0x19: "n",
  0x1a: "ch", 0x1b: "chh", 0x1c: "j", 0x1d: "jh", 0x1e: "n",
  0x1f: "t", 0x20: "th", 0x21: "d", 0x22: "dh", 0x23: "n",
  0x24: "t", 0x25: "th", 0x26: "d", 0x27: "dh", 0x28: "n", 0x29: "n",
  0x2a: "p", 0x2b: "ph", 0x2c: "b", 0x2d: "bh", 0x2e: "m",
  0x2f: "y", 0x30: "r", 0x31: "r", 0x32: "l", 0x33: "l", 0x34: "zh", 0x35: "v",
  0x36: "sh", 0x37: "sh", 0x38: "s", 0x39: "h",
}; // prettier-ignore
/** With a dot under it, a letter has another sound. */
const DOTTED: Record<number, string> = { 0x15: "q", 0x16: "kh", 0x17: "gh", 0x1c: "z", 0x21: "d", 0x22: "dh", 0x2b: "f", 0x2f: "y", 0x38: "sh", 0x32: "l" };
const VOWELS: Record<number, string> = {
  0x05: "a", 0x06: "aa", 0x07: "i", 0x08: "ee", 0x09: "u", 0x0a: "oo", 0x0b: "ri", 0x0d: "e", 0x0e: "e", 0x0f: "e",
  0x10: "ai", 0x11: "o", 0x12: "o", 0x13: "o", 0x14: "au",
  0x3e: "aa", 0x3f: "i", 0x40: "ee", 0x41: "u", 0x42: "oo", 0x43: "ri", 0x45: "e", 0x46: "e", 0x47: "e", 0x48: "ai",
  0x49: "o", 0x4a: "o", 0x4b: "o", 0x4c: "au",
}; // prettier-ignore

const BENGALI = 0x980;
const GURMUKHI = 0xa00;
const TAMIL = 0xb80;
const VIRAMA = 0x4d;
const NUKTA = 0x3c;
const OWN: Record<number, Record<number, string>> = {
  [BENGALI]: { 0x2f: "j", 0x35: "b" },
  [TAMIL]: { 0x1a: "s", 0x24: "th" },
};

interface Syllable {
  /** The consonants it starts with, one entry each. */
  c: string[];
  /** Its vowel; "" for none. */
  v: string;
  /** The vowel is the one a bare consonant carries, which speech may drop. */
  bare: boolean;
  nasal: boolean;
  /** Anything after it, such as a full stop or a number. */
  tail: string;
}

function indicWord(word: string): string {
  const out: Syllable[] = [];
  let joined = false;
  let doubled = false;
  let block = 0x900;
  /** The letter before, which a dot changes. */
  let before = 0;
  for (const ch of word) {
    const code = ch.codePointAt(0)!;
    if (code >= 0x200c) continue; // joiners
    if (code === 0x964 || code === 0x965) {
      (out.at(-1) ?? push(out)).tail += ".";
      continue;
    }
    block = code & ~0x7f;
    const at = code & 0x7f;
    const last = out.at(-1);
    const consonant = OWN[block]?.[at] ?? CONSONANTS[at];
    if (at >= 0x15 && at <= 0x39 && consonant) {
      if (joined && last) last.c.push(consonant);
      else push(out).c.push(consonant);
      const now = out.at(-1)!;
      if (doubled) now.c.unshift(consonant[0]!);
      now.v = block === BENGALI ? "o" : "a";
      now.bare = true;
      joined = doubled = false;
    } else if (at === NUKTA && last?.c.length) {
      last.c[last.c.length - 1] = DOTTED[before] ?? last.c.at(-1)!;
    } else if (at === VIRAMA && last) {
      last.v = "";
      last.bare = false;
      joined = true;
    } else if (VOWELS[at] !== undefined && at < 0x15) {
      push(out).v = VOWELS[at];
      joined = false;
    } else if (VOWELS[at] !== undefined && last) {
      last.v = VOWELS[at];
      last.bare = false;
    } else if (block === GURMUKHI && at === 0x71) {
      doubled = true;
    } else if ((at === 0x01 || at === 0x02 || (block === GURMUKHI && at === 0x70)) && last) {
      last.nasal = true;
    } else if (at === 0x03 && last) {
      last.tail += "h";
    } else if (at >= 0x66 && at <= 0x6f) {
      (last ?? push(out)).tail += String(at - 0x66);
    }
    before = at;
  }
  // The south keeps every vowel it writes; the north drops many when speaking.
  if (block < TAMIL) dropVowels(out);
  return spell(out, block);
}

function push(out: Syllable[]): Syllable {
  const s: Syllable = { c: [], v: "", bare: false, nasal: false, tail: "" };
  out.push(s);
  return s;
}

function dropVowels(s: Syllable[]) {
  const last = s.at(-1);
  if (last?.bare && s.length > 1 && !last.nasal && !last.tail.startsWith("h")) {
    // "satya", "chandra": a cluster ending like this keeps its vowel; "zikr", "umr" do not.
    if (!/([^,]+,[yv]|[td]h?,r)$/.test(last.c.join(","))) last.v = "";
  }
  for (let i = s.length - 2; i > 0; i--) {
    const [before, here, after] = [s[i - 1]!, s[i]!, s[i + 1]!];
    const open = before.v !== "" && !before.nasal;
    if (here.bare && !here.nasal && here.c.length === 1 && open && after.c.length === 1 && after.v !== "") here.v = "";
  }
}

const LAST: Record<string, string> = { aa: "a", ee: "i", oo: "u" };

function spell(s: Syllable[], block: number): string {
  let text = "";
  s.forEach((x, i) => {
    let c = x.c.join("");
    // "jny" is said "gy"; a doubled "ch" is written once.
    c = c.replace(/^jn/, block === TAMIL ? "jn" : "gy").replace(/chch/, "cch").replace(/cchh/, "chh");
    if (block === TAMIL) c = c.replace(/^ss/, "cch").replace(/^thth/, "tth");
    const end = i === s.length - 1;
    let v = x.v;
    // Long vowels are written short where people do: at the end, and "nahin".
    if (end && LAST[v] && (!x.nasal || v === "ee") && (c || i > 0)) v = LAST[v]!;
    if (x.nasal && v === "e" && end) v = "ei";
    const next = s[i + 1]?.c[0] ?? "";
    // An i glides into a vowel after it: "chaahiye", "teriyaan".
    if ((v === "i" || v === "ee") && !x.nasal && !end && !next && /^[aeo]/.test(s[i + 1]!.v) && s[i + 1]!.v !== "ee") v = "iy";
    text += c + v + (x.nasal ? (/^[pbm]/.test(next) ? "m" : "n") : "") + x.tail;
  });
  return text;
}

// Korean, in the Revised Romanization, with the sounds that change between syllables.

const STARTS = ["g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t", "p", "h"];
const MIDDLES = ["a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we", "wi", "yu", "eu", "ui", "i"]; // prettier-ignore
/** How each final is said at the end, and how it carries over to a vowel after it. */
const ENDS: [string, string][] = [
  ["", ""], ["k", "g"], ["k", "kk"], ["k", "ks"], ["n", "n"], ["n", "nj"], ["n", "n"], ["t", "d"], ["l", "r"],
  ["k", "lg"], ["m", "lm"], ["l", "lb"], ["l", "ls"], ["l", "lt"], ["p", "lp"], ["l", "r"], ["m", "m"], ["p", "b"],
  ["p", "ps"], ["t", "s"], ["t", "ss"], ["ng", "ng"], ["t", "j"], ["t", "ch"], ["k", "k"], ["t", "t"], ["p", "p"], ["t", ""],
]; // prettier-ignore
const HARDER: Record<string, string> = { g: "k", d: "t", j: "ch" };
const NASAL: Record<string, string> = { k: "ng", t: "n", p: "m" };

function hangulWord(word: string): string {
  const parts = [...word].map((ch) => {
    const n = ch.codePointAt(0)! - 0xac00;
    return { start: STARTS[Math.floor(n / 588)]!, mid: MIDDLES[Math.floor((n % 588) / 28)]!, end: n % 28 };
  });
  let text = "";
  parts.forEach((p, i) => {
    text += p.start + p.mid;
    const next = parts[i + 1];
    if (!p.end) return;
    let [said] = ENDS[p.end]!;
    const [, carried] = ENDS[p.end]!;
    if (!next) {
      text += said;
      return;
    }
    if (next.start === "") {
      // "gachi", "haedoji": t and d soften before i.
      text += next.mid === "i" && p.end === 25 ? "ch" : next.mid === "i" && p.end === 7 ? "j" : carried;
      return;
    }
    // A silent h makes the next consonant harder: "joko".
    if ((p.end === 27 || p.end === 6 || p.end === 15) && HARDER[next.start]) {
      next.start = HARDER[next.start]!;
      text += p.end === 27 ? "" : said;
      return;
    }
    if (next.start === "r") {
      if (said === "n" || said === "l") {
        said = "l";
        next.start = "l";
      } else {
        next.start = "n";
      }
    } else if (next.start === "n" && said === "l") {
      next.start = "l";
    }
    if (next.start === "n" || next.start === "m") said = NASAL[said] ?? said;
    text += said;
  });
  return text;
}

// Cyrillic and Greek, letter by letter, keeping capitals.

const CYR: Record<string, string> = {
  а: "a", б: "b", в: "v", г: "g", д: "d", е: "e", ё: "yo", ж: "zh", з: "z", и: "i", й: "y", к: "k", л: "l", м: "m",
  н: "n", о: "o", п: "p", р: "r", с: "s", т: "t", у: "u", ф: "f", х: "kh", ц: "ts", ч: "ch", ш: "sh", щ: "shch",
  ъ: "", ы: "y", ь: "", э: "e", ю: "yu", я: "ya", і: "i", ї: "yi", є: "ye", ґ: "g", ў: "w", ј: "j", љ: "lj", њ: "nj",
  ћ: "c", ђ: "dj", џ: "dz",
}; // prettier-ignore

const likeFirst = (from: string, to: string) =>
  from !== from.toLowerCase() && to ? to[0]!.toUpperCase() + to.slice(1) : to;

function cyrillicWord(word: string): string {
  const letters = [...word];
  return letters
    .map((ch, i) => {
      const low = ch.toLowerCase();
      // "ye" at the start of a word and after a vowel or a sign.
      const soft = low === "е" && (i === 0 || /[аеёиоуыэюяъь]/i.test(letters[i - 1]!));
      return likeFirst(ch, soft ? "ye" : (CYR[low] ?? ch));
    })
    .join("");
}

const GRK: Record<string, string> = {
  α: "a", β: "v", γ: "g", δ: "d", ε: "e", ζ: "z", η: "i", θ: "th", ι: "i", κ: "k", λ: "l", μ: "m", ν: "n", ξ: "x",
  ο: "o", π: "p", ρ: "r", σ: "s", ς: "s", τ: "t", υ: "y", φ: "f", χ: "h", ψ: "ps", ω: "o",
}; // prettier-ignore

function greekWord(word: string): string {
  const plain = word.normalize("NFD").replace(/[\u0300-\u036f]/g, "");
  return plain
    .replace(/ου|αι|ει|οι|αυ|ευ|γγ|γκ|^μπ|^ντ|[\u0370-\u03ff]/gi, (m) => {
      const low = m.toLowerCase();
      const pair: Record<string, string> = { ου: "ou", αι: "e", ει: "i", οι: "i", αυ: "av", ευ: "ev", γγ: "ng", γκ: "gk", μπ: "b", ντ: "d" };
      return likeFirst(m[0]!, pair[low] ?? GRK[low] ?? m);
    });
}
