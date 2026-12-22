// Tests lyrics in Latin letters (src/lib/romanize.ts) on words people know the spelling of.
// Run by `npm run check`.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const src = readFileSync(fileURLToPath(new URL("../src/lib/romanize.ts", import.meta.url)), "utf8");
const m = await import(
  "data:text/javascript;base64," +
    Buffer.from(ts.transpileModule(src, { compilerOptions: { module: "ES2022", target: "ES2022" } }).outputText).toString("base64")
);

const words = {
  // Hindi
  ज़िंदगी: "zindagi", तुझे: "tujhe", मैं: "main", भूल: "bhool", जाऊँ: "jaaoon", लड़की: "ladki", मोहब्बत: "mohabbat",
  धड़कन: "dhadkan", समझना: "samajhna", मतलब: "matlab", नहीं: "nahin", में: "mein", प्यार: "pyaar", दर्द: "dard",
  सत्य: "satya", क्या: "kya", हुआ: "hua", गई: "gai", है: "hai", न: "na", ज्ञान: "gyaan", अच्छा: "achha", करता: "karta",
  फ़िर: "fir", ख़्वाब: "khvaab", "तेरा मेरा।": "tera mera.", सपने: "sapne", आसमान: "aasmaan", दिल: "dil", हूँ: "hoon", नमः: "namah", चन्द्र: "chandra", फ़िक्र: "fikr",
  // Punjabi, Gujarati, Bengali, Tamil, Telugu
  ਪਿਆਰ: "piyaar", ਹੀਰੀਏ: "heeriye", ਰਹੀਆਂ: "rahiyaan", ਆ: "aa", चाहिए: "chaahiye", ਦਿੱਲੀ: "dilli", પ્રેમ: "prem", আমি: "aami", தமிழ்: "thamizh", ప్రేమ: "prema",
  // Korean
  사랑해: "saranghae", 감사합니다: "gamsahamnida", 같이: "gachi", 좋아: "joa", 좋고: "joko", 한국어: "hangugeo", 신라: "silla",
  없어: "eopseo", 설날: "seollal", 괜찮아: "gwaenchana", 독립: "dongnip", 안녕: "annyeong",
  // Russian, Ukrainian, Greek
  Привет: "Privet", "Я люблю": "Ya lyublyu", моё: "moyo", есть: "yest", Україна: "Ukrayina", αγάπη: "agapi", μπορώ: "boro",
  // Left as they are
  hello: "hello", "Tera ज़िक्र": "Tera zikr", 君の: "君の", "کہ جب": "کہ جب",
}; // prettier-ignore

let bad = 0;
for (const [from, to] of Object.entries(words)) {
  const got = m.romanize(from);
  if (got !== to) {
    console.error(`  ${from}: ${got}, expected ${to}`);
    bad++;
  }
}
if (bad) process.exit(1);
console.log(`Latin letters check passed: ${Object.keys(words).length} words.`);
