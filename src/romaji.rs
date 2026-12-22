//! Japanese and Korean lyrics in Latin letters, worked out on this computer.
//!
//! Japanese: the line is split into words with a small dictionary (from IPADIC) that also gives
//! each word's reading; the split with the lowest total cost wins. Korean: Hangul spells its
//! sounds, so only the letters and a few sound changes between syllables are needed.

use std::collections::{HashMap, HashSet};
use std::io::{BufReader, Read};

static DICT: &[u8] = include_bytes!("../assets/ja.dict");
const LONGEST: usize = 8;

fn is_kanji(c: char) -> bool {
    matches!(c, '\u{4e00}'..='\u{9fff}' | '々' | '〆')
}
fn is_hiragana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{3096}')
}
fn is_kana(c: char) -> bool {
    is_hiragana(c) || matches!(c, '\u{30a1}'..='\u{30fa}' | 'ー')
}
fn is_hangul(c: char) -> bool {
    matches!(c, '\u{ac00}'..='\u{d7a3}')
}

/// Does this text have anything to romanize? (Chinese has no kana: its readings aren't known here.)
pub fn applies(text: &str) -> bool {
    text.chars().any(|c| is_kana(c) || is_hangul(c))
}

/// Each line in Latin letters; empty where there is nothing to change.
pub fn lines(lines: &[String]) -> Vec<String> {
    let all: String = lines.join("\n");
    if !applies(&all) {
        return vec![String::new(); lines.len()];
    }
    let japanese = all.chars().any(is_kana);
    let dict = if japanese { lookup(lines) } else { HashMap::new() };
    lines
        .iter()
        .map(|l| {
            if l.chars().any(is_hangul) {
                korean(l)
            } else if japanese && l.chars().any(|c| is_kana(c) || is_kanji(c)) {
                self::japanese(l, &dict)
            } else {
                String::new()
            }
        })
        .collect()
}

#[derive(Clone, Debug)]
struct Entry {
    /// Katakana; empty = the word is written in kana already.
    reading: String,
    cost: i32,
    /// 1 particle, 2 auxiliary verb, 0 anything else.
    kind: u8,
}

/// The dictionary entries these lines could need. The dictionary is streamed past them rather
/// than loaded, so it never takes up memory.
fn lookup(lines: &[String]) -> HashMap<String, Entry> {
    let mut want: HashSet<String> = HashSet::new();
    for l in lines {
        let c: Vec<char> = l.chars().collect();
        for i in 0..c.len() {
            for n in 1..=LONGEST.min(c.len() - i) {
                if !(is_kana(c[i + n - 1]) || is_kanji(c[i + n - 1])) {
                    break;
                }
                want.insert(c[i..i + n].iter().collect());
            }
        }
    }
    let mut found = HashMap::new();
    let mut r = BufReader::with_capacity(64 * 1024, flate2::read::ZlibDecoder::new(DICT));
    let mut word: Vec<char> = Vec::new();
    let mut one = [0u8; 1];
    let field = |r: &mut BufReader<_>| -> Option<Vec<u8>> {
        let mut v = Vec::new();
        std::io::BufRead::read_until(r, b'\t', &mut v).ok()?;
        (v.pop() == Some(b'\t')).then_some(v)
    };
    // Each entry: letters shared with the previous word, the rest of the word, its reading
    // (katakana less 0x3000, a byte each), its cost / 64 and its kind.
    while r.read_exact(&mut one).is_ok() {
        word.truncate(one[0] as usize);
        let (Some(rest), Some(reading)) = (field(&mut r), field(&mut r)) else { break };
        word.extend(String::from_utf8_lossy(&rest).chars());
        let mut tail = [0u8; 2];
        if r.read_exact(&mut tail).is_err() {
            break;
        }
        let w: String = word.iter().collect();
        if want.contains(&w) {
            let reading = reading.iter().filter_map(|b| char::from_u32(0x3000 + *b as u32)).collect();
            found.insert(w, Entry { reading, cost: tail[0] as i32 * 64 - 3000, kind: tail[1] });
        }
    }
    // Words the dictionary reads differently from how songs sing them.
    for (w, k) in [("愛し", "アイシ"), ("何度", "ナンド"), ("何回", "ナンカイ"), ("何年", "ナンネン"), ("何時", "ナンジ"), ("何処", "ドコ"), ("一人", "ヒトリ"), ("明日", "アシタ"), ("昏い", "クライ")] {
        found.insert(w.into(), Entry { reading: k.into(), cost: 2000, kind: 0 });
    }
    found
}

fn japanese(line: &str, dict: &HashMap<String, Entry>) -> String {
    let c: Vec<char> = line.chars().collect();
    let mut out: Vec<(String, u8, bool)> = Vec::new(); // (kana or plain text, kind, is Japanese)
    let mut i = 0;
    while i < c.len() {
        let jp = |c: char| is_kana(c) || is_kanji(c);
        let start = i;
        while i < c.len() && jp(c[i]) == jp(c[start]) {
            i += 1;
        }
        if jp(c[start]) {
            out.extend(split(&c[start..i], dict).into_iter().map(|(k, kind)| (k, kind, true)));
        } else {
            out.push((c[start..i].iter().collect(), 0, false));
        }
    }
    let mut s = String::new();
    let mut pending = String::new(); // a word still growing (し+た, 知っ+た)
    let mut stem = false;
    let flush = |s: &mut String, word: &mut String| {
        if !word.is_empty() {
            if s.chars().last().is_some_and(|c| c.is_alphanumeric() || matches!(c, ',' | '.' | '!' | '?')) {
                s.push(' ');
            }
            s.push_str(&kana(word));
            word.clear();
        }
    };
    for (text, kind, jp) in out {
        if !jp {
            flush(&mut s, &mut pending);
            let t: String = text.chars().map(punctuation).collect();
            if s.chars().last().is_some_and(char::is_alphanumeric) && t.starts_with(char::is_alphanumeric) {
                s.push(' ');
            }
            s.push_str(&t);
            continue;
        }
        let (kind, this_stem) = (kind & 0xf, kind & 0x10 != 0);
        let joins = stem && matches!(text.as_str(), "て" | "てる" | "てた" | "ない" | "なかっ" | "なく" | "たい" | "たく" | "ちゃ")
            || pending.ends_with(['っ', 'ッ']) || kind == 2 && !matches!(text.as_str(), "です" | "だ" | "だっ" | "でし") || kind == 2 && text == "だ" && pending.ends_with(['ん', 'ン']) || text.starts_with(['ぁ', 'ぃ', 'ぅ', 'ぇ', 'ぉ', 'ー', 'ゃ', 'ゅ', 'ょ', 'っ', 'ん']);
        if !(joins && !pending.is_empty()) {
            flush(&mut s, &mut pending);
        }
        stem = this_stem;
        // Particles are said differently from how they're spelled.
        pending.push_str(match (text.as_str(), kind) {
            ("は", 1) => "わ",
            ("へ", 1) => "え",
            ("を", _) => "お",
            _ => &text,
        });
    }
    flush(&mut s, &mut pending);
    s.trim().to_string()
}

fn punctuation(c: char) -> char {
    match c {
        '　' => ' ',
        '、' => ',',
        '。' => '.',
        '！' => '!',
        '？' => '?',
        '（' => '(',
        '）' => ')',
        '「' | '」' | '『' | '』' => '"',
        '・' => ' ',
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        c => c,
    }
}

/// The cheapest way to cut a run of Japanese into words: (reading in kana, kind).
fn split(c: &[char], dict: &HashMap<String, Entry>) -> Vec<(String, u8)> {
    const WORD: i32 = 4000; // fewer, longer words are likelier
    let mut best: Vec<Option<(i32, usize, String, u8)>> = vec![None; c.len() + 1];
    best[0] = Some((0, 0, String::new(), 0));
    for i in 0..c.len() {
        let Some(at) = best[i].as_ref().map(|b| b.0) else { continue };
        for n in 1..=LONGEST.min(c.len() - i) {
            let w: String = c[i..i + n].iter().collect();
            let (mut cost, reading, kind) = match dict.get(&w) {
                Some(e) => (e.cost, if e.reading.is_empty() { w.clone() } else { e.reading.clone() }, e.kind),
                None if n == 1 => (20_000, w.clone(), 0),
                None => continue,
            };
            if n == 1 && kind == 0 && is_hiragana(c[i]) {
                cost += 6000; // a lone letter is rarely a word
            }
            // 教えて: the kana belong to the kanji before them, so prefer a word with both.
            if n == 1 && is_kanji(c[i]) && c.get(i + 1).is_some_and(|c| is_hiragana(*c)) {
                cost += 3000;
            }
            let total = at + cost + WORD;
            if best[i + n].as_ref().is_none_or(|b| total < b.0) {
                // Bit 4: a verb or adjective stem, so its ending belongs to it (教え + て).
                let stem = is_hiragana(c[i + n - 1]) && c[i..i + n].iter().any(|c| is_kanji(*c));
                best[i + n] = Some((total, i, reading, kind | (stem as u8) << 4));
            }
        }
    }
    let mut out = Vec::new();
    let mut i = c.len();
    while i > 0 {
        let Some((_, from, r, k)) = best[i].take() else { break };
        out.push((r, k));
        i = from;
    }
    out.reverse();
    out
}

/// Kana → Hepburn romaji.
fn kana(s: &str) -> String {
    let hira: Vec<char> = s.chars().map(|c| if matches!(c, '\u{30a1}'..='\u{30f6}') { char::from_u32(c as u32 - 0x60).unwrap_or(c) } else { c }).collect();
    let mut out = String::new();
    let mut double = false;
    let mut i = 0;
    while i < hira.len() {
        let (c, next) = (hira[i], hira.get(i + 1).copied());
        if c == 'っ' {
            double = true;
            i += 1;
            continue;
        }
        if c == 'ー' {
            if let Some(v) = out.chars().last().filter(|v| "aeiou".contains(*v)) {
                out.push(v);
            }
            i += 1;
            continue;
        }
        let base = syllable(c);
        // き + ゃ → kya, し + ょ → sho; ふ + ぁ → fa, て + ぃ → ti.
        let small = match next {
            Some('ゃ') => "a",
            Some('ゅ') => "u",
            Some('ょ') => "o",
            _ => "",
        };
        let vowel = match next {
            Some('ぁ') => "a",
            Some('ぃ') => "i",
            Some('ぅ') => "u",
            Some('ぇ') => "e",
            Some('ぉ') => "o",
            _ => "",
        };
        let mut syl = if !small.is_empty() && base.len() > 1 && base.ends_with('i') {
            i += 1;
            let stem = &base[..base.len() - 1];
            if matches!(stem, "sh" | "ch" | "j") { format!("{stem}{small}") } else { format!("{stem}y{small}") }
        } else if !vowel.is_empty() && (matches!(c, 'ふ' | 'ゔ' | 'て' | 'で' | 'う' | 'し' | 'ち' | 'じ' | 'と' | 'ど' | 'つ')) {
            i += 1;
            let stem = if c == 'う' { "w" } else { &base[..base.len() - 1] };
            format!("{stem}{vowel}")
        } else if base.is_empty() {
            c.to_string()
        } else {
            base.to_string()
        };
        if double {
            if let Some(f) = syl.chars().next().filter(|f| f.is_ascii_alphabetic() && !"aeiou".contains(*f)) {
                syl.insert(0, if syl.starts_with("ch") { 't' } else { f });
            }
            double = false;
        }
        // shin'ya, not shinya: n before a vowel or y.
        if out.ends_with('n') && i > 0 && hira.get(i - 1) == Some(&'ん') && syl.starts_with(['a', 'i', 'u', 'e', 'o', 'y']) {
            out.push('\'');
        }
        out.push_str(&syl);
        i += 1;
    }
    out
}

fn syllable(c: char) -> &'static str {
    match c {
        'あ' | 'ぁ' => "a", 'い' | 'ぃ' => "i", 'う' | 'ぅ' => "u", 'え' | 'ぇ' => "e", 'お' | 'ぉ' => "o",
        'か' | 'ゕ' => "ka", 'き' => "ki", 'く' => "ku", 'け' | 'ゖ' => "ke", 'こ' => "ko",
        'が' => "ga", 'ぎ' => "gi", 'ぐ' => "gu", 'げ' => "ge", 'ご' => "go",
        'さ' => "sa", 'し' => "shi", 'す' => "su", 'せ' => "se", 'そ' => "so",
        'ざ' => "za", 'じ' => "ji", 'ず' => "zu", 'ぜ' => "ze", 'ぞ' => "zo",
        'た' => "ta", 'ち' => "chi", 'つ' => "tsu", 'て' => "te", 'と' => "to",
        'だ' => "da", 'ぢ' => "ji", 'づ' => "zu", 'で' => "de", 'ど' => "do",
        'な' => "na", 'に' => "ni", 'ぬ' => "nu", 'ね' => "ne", 'の' => "no",
        'は' => "ha", 'ひ' => "hi", 'ふ' => "fu", 'へ' => "he", 'ほ' => "ho",
        'ば' => "ba", 'び' => "bi", 'ぶ' => "bu", 'べ' => "be", 'ぼ' => "bo",
        'ぱ' => "pa", 'ぴ' => "pi", 'ぷ' => "pu", 'ぺ' => "pe", 'ぽ' => "po",
        'ま' => "ma", 'み' => "mi", 'む' => "mu", 'め' => "me", 'も' => "mo",
        'や' | 'ゃ' => "ya", 'ゆ' | 'ゅ' => "yu", 'よ' | 'ょ' => "yo",
        'ら' => "ra", 'り' => "ri", 'る' => "ru", 'れ' => "re", 'ろ' => "ro",
        'わ' | 'ゎ' => "wa", 'ゐ' => "i", 'ゑ' => "e", 'を' => "o", 'ん' => "n", 'ゔ' => "vu",
        _ => "",
    }
}

/// Hangul → Revised Romanization, with the sound changes heard between syllables.
fn korean(line: &str) -> String {
    const LEAD: [&str; 19] = ["g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t", "p", "h"];
    const VOWEL: [&str; 21] = ["a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we", "wi", "yu", "eu", "ui", "i"];
    // The final consonant said on its own, and (what stays, what moves over) before a vowel.
    const TAIL: [(&str, &str, &str); 28] = [
        ("", "", ""), ("k", "", "g"), ("k", "", "kk"), ("k", "k", "s"), ("n", "", "n"), ("n", "n", "j"), ("n", "", "n"), ("t", "", "d"),
        ("l", "", "r"), ("k", "l", "g"), ("m", "l", "m"), ("l", "l", "b"), ("l", "l", "s"), ("l", "l", "t"), ("p", "l", "p"), ("l", "", "r"),
        ("m", "", "m"), ("p", "", "b"), ("p", "p", "s"), ("t", "", "s"), ("t", "", "ss"), ("ng", "ng", ""), ("t", "", "j"), ("t", "", "ch"),
        ("k", "", "k"), ("t", "", "t"), ("p", "", "p"), ("t", "", ""),
    ];
    let c: Vec<char> = line.chars().collect();
    let parts = |c: char| is_hangul(c).then(|| { let i = c as usize - 0xac00; (i / 588, i % 588 / 28, i % 28) });
    let mut out = String::new();
    let mut carry: Option<&str> = None; // the start the previous syllable's end gives this one
    for (i, ch) in c.iter().enumerate() {
        let Some((l, v, t)) = parts(*ch) else {
            out.push(punctuation(*ch));
            continue;
        };
        out.push_str(carry.take().unwrap_or(LEAD[l]));
        out.push_str(VOWEL[v]);
        let next = c.get(i + 1).and_then(|n| parts(*n)).map(|n| n.0);
        let (alone, stays, moves) = TAIL[t];
        match next {
            // Before a silent ㅇ the consonant is said at the start of the next syllable.
            Some(11) if t != 0 => {
                out.push_str(stays);
                carry = Some(moves);
            }
            // k/t/p soften before n and m: 합니다 hamnida.
            Some(2 | 6) if matches!(alone, "k" | "t" | "p") => out.push_str(match alone { "k" => "ng", "t" => "n", _ => "m" }),
            // l + r, n + r → ll.
            Some(5) if matches!(alone, "l" | "n") => {
                out.push('l');
                carry = Some("l");
            }
            Some(2) if alone == "l" => {
                out.push('l');
                carry = Some("l");
            }
            // ㅎ + ㄱ/ㄷ/ㅈ → k/t/ch: 좋다 jota.
            Some(n @ (0 | 3 | 12)) if matches!(t, 6 | 15 | 27) => {
                out.push_str(match t { 6 => "n", 15 => "l", _ => "" });
                carry = Some(match n { 0 => "k", 3 => "t", _ => "ch" });
            }
            _ => out.push_str(alone),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    fn one(s: &str) -> String {
        super::lines(&[s.to_string()]).remove(0)
    }

    #[test]
    fn japanese() {
        for (jp, want) in [
            ("君の名は希望と今知った", "kimi no na wa kibou to ima shitta"),
            ("夜に駆ける", "yoru ni kakeru"),
            ("今日はあなたへ手紙を書く", "kyou wa anata e tegami o kaku"),
            ("心の中で叫んだ", "kokoro no naka de sakenda"),
            ("紅蓮の弓矢", "guren no yumiya"),
            ("愛してる", "aishiteru"),
            ("最後にあなたが教えてくれた", "saigo ni anata ga oshiete kureta"),
            ("戻らない幸せがあることを", "modoranai shiawase ga aru koto o"),
            ("何度でも花が咲く", "nando demo hana ga saku"),
        ] {
            assert_eq!(one(jp), want, "{jp}");
        }
        assert_eq!(super::kana("シャッター"), "shattaa");
        assert_eq!(super::kana("ちゃっちゃ"), "chatcha");
        assert_eq!(super::kana("しんや"), "shin'ya");
        assert_eq!(super::kana("ファイト"), "faito");
        // English in the middle keeps its place.
        assert_eq!(one("Oh baby 君が好き"), "Oh baby kimi ga suki");
    }

    #[test]
    fn korean() {
        for (kr, want) in [("사랑해요", "saranghaeyo"), ("안녕하세요", "annyeonghaseyo"), ("감사합니다", "gamsahamnida"), ("좋다", "jota"), ("음악을", "eumageul"), ("신라", "silla"), ("보고 싶다", "bogo sipda")] {
            assert_eq!(one(kr), want, "{kr}");
        }
    }

    #[test]
    fn leaves_the_rest() {
        assert_eq!(one("Hello world"), "");
        // Chinese: no kana, so no guess.
        assert_eq!(one("我爱你"), "");
    }
}
