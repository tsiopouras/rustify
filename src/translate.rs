//! Lyrics translation, only when the user picks a language. MyMemory needs no account but has a
//! small daily allowance; with the user's own DeepL key, DeepL translates instead. Results are
//! kept on disk, so a song is only ever translated once.

use crate::net::Shield;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::time::Duration;

pub const LANGUAGES: [(&str, &str); 15] = [
    ("en", "English"), ("el", "Ελληνικά"), ("es", "Español"), ("fr", "Français"), ("de", "Deutsch"), ("it", "Italiano"), ("pt", "Português"), ("nl", "Nederlands"),
    ("tr", "Türkçe"), ("sq", "Shqip"), ("ru", "Русский"), ("uk", "Українська"), ("ar", "العربية"), ("ja", "日本語"), ("ko", "한국어"),
];

fn cache_file(text: &str, to: &str) -> std::path::PathBuf {
    let h = Sha256::digest(format!("{to}\n{text}").as_bytes());
    let name: String = h.iter().take(16).map(|b| format!("{b:02x}")).collect();
    crate::config::cache_dir().join("translations").join(name)
}

/// Each line translated to `to`; empty where nothing needs translating.
pub fn lines(shield: &Shield, lines: &[String], to: &str, deepl_key: &str) -> Result<Vec<String>, String> {
    let file = cache_file(&lines.join("\n"), to);
    if let Some(v) = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok()).filter(|v| v.len() == lines.len()) {
        return Ok(v);
    }
    // Choruses repeat: translate each different line once.
    let mut unique: Vec<&str> = Vec::new();
    for l in lines.iter().map(|l| l.trim()).filter(|l| l.chars().any(char::is_alphabetic)) {
        if !unique.contains(&l) {
            unique.push(l);
        }
    }
    if unique.is_empty() {
        return Ok(vec![String::new(); lines.len()]);
    }
    let done = if deepl_key.trim().is_empty() { my_memory(shield, &unique, to)? } else { deepl(shield, &unique, to, deepl_key.trim())? };
    let out: Vec<String> = lines
        .iter()
        .map(|l| {
            let t = unique.iter().position(|u| *u == l.trim()).map(|i| done[i].trim().to_string()).unwrap_or_default();
            // Already in that language: don't print the line twice.
            if t.to_lowercase() == l.trim().to_lowercase() { String::new() } else { t }
        })
        .collect();
    if let Some(d) = file.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&file, serde_json::to_string(&out).unwrap_or_default());
    Ok(out)
}

fn deepl(shield: &Shield, text: &[&str], to: &str, key: &str) -> Result<Vec<String>, String> {
    // Free keys end in ":fx" and have their own address.
    let host = if key.ends_with(":fx") { "https://api-free.deepl.com" } else { "https://api.deepl.com" };
    let url = format!("{host}/v2/translate");
    shield.check(&url)?;
    let target = match to {
        "en" => "EN-US".to_string(),
        "pt" => "PT-PT".into(),
        t => t.to_uppercase(),
    };
    let mut out = Vec::new();
    // At most 50 texts in one request.
    for part in text.chunks(50) {
        let mut r = crate::net::agent()
            .post(&url)
            .header("Authorization", &format!("DeepL-Auth-Key {key}"))
            .send_json(serde_json::json!({ "text": part, "target_lang": target }))
            .map_err(|e| format!("Couldn't reach DeepL: {e}"))?;
        match r.status().as_u16() {
            200 => {}
            403 => return Err("DeepL didn't accept your key. Check it in Settings → Lyrics.".into()),
            456 => return Err("Your DeepL allowance for this month is used up.".into()),
            400 => return Err("DeepL can't translate to that language.".into()),
            s => return Err(format!("DeepL answered with an error (HTTP {s}).")),
        }
        let v: Value = r.body_mut().read_json().map_err(|e| e.to_string())?;
        out.extend(v["translations"].as_array().into_iter().flatten().map(|t| t["text"].as_str().unwrap_or("").to_string()));
    }
    if out.len() == text.len() { Ok(out) } else { Err("DeepL's answer didn't match the lyrics.".into()) }
}

const LIMIT: usize = 480; // MyMemory takes 500 bytes at a time.

/// Lines grouped into requests of at most `LIMIT` bytes; longer lines are cut at a character.
fn batches<'a>(text: &[&'a str]) -> Vec<Vec<&'a str>> {
    let mut out: Vec<Vec<&str>> = Vec::new();
    let mut size = 0;
    for l in text {
        let mut end = l.len().min(LIMIT);
        while !l.is_char_boundary(end) {
            end -= 1;
        }
        let l = &l[..end];
        if out.is_empty() || size + l.len() + 1 > LIMIT {
            out.push(Vec::new());
            size = 0;
        }
        size += l.len() + 1;
        out.last_mut().unwrap().push(l);
    }
    out
}

fn my_memory(shield: &Shield, text: &[&str], to: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for part in batches(text) {
        let joined = ask(shield, &part.join("\n"), to)?;
        let got: Vec<String> = joined.lines().map(str::to_owned).collect();
        if got.len() == part.len() {
            out.extend(got);
        } else {
            // The line breaks got lost: ask line by line, so every translation sits under its own line.
            for l in part {
                out.push(ask(shield, l, to)?.replace('\n', " "));
            }
        }
    }
    Ok(out)
}

fn ask(shield: &Shield, text: &str, to: &str) -> Result<String, String> {
    let base = crate::api::dev_override("RUSTIFY_TRANSLATE_BASE").unwrap_or_else(|| "https://api.mymemory.translated.net".into());
    let url = format!("{base}/get");
    shield.check(&url)?;
    let mut r = crate::net::agent()
        .get(&url)
        .query("q", text)
        .query("langpair", format!("Autodetect|{to}"))
        .config()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .call()
        .map_err(|e| format!("Couldn't reach the translation service: {e}"))?;
    let status = r.status().as_u16();
    let used_up = "Today's free translations are used up (about 5,000 letters a day). Try again tomorrow, or add a free DeepL key in Settings → Lyrics.";
    if status == 429 {
        return Err(used_up.into());
    }
    let v: Value = r.body_mut().read_json().map_err(|_| format!("The translation service answered with an error (HTTP {status})."))?;
    let t = v["responseData"]["translatedText"].as_str().unwrap_or("");
    if t.contains("MYMEMORY WARNING") || v["quotaFinished"].as_bool() == Some(true) {
        return Err(used_up.into());
    }
    // The source already is that language.
    if t.contains("SELECT TWO DISTINCT LANGUAGES") {
        return Ok(text.to_string());
    }
    let code = v["responseStatus"].as_u64().or(v["responseStatus"].as_str().and_then(|s| s.parse().ok())).unwrap_or(status as u64);
    if code != 200 || t.is_empty() {
        return Err("The translation service couldn't translate this song.".into());
    }
    Ok(t.replace("&#39;", "'").replace("&quot;", "\"").replace("&amp;", "&"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn requests_stay_small() {
        let long = "ö".repeat(400);
        let text = ["one", "two", long.as_str(), "three"];
        let b = super::batches(&text);
        assert!(b.iter().all(|p| p.join("\n").len() <= super::LIMIT));
        assert_eq!(b.iter().map(Vec::len).sum::<usize>(), 4);
        assert_eq!(b[0], ["one", "two"]);
    }
}
