//! Host tests only: a small JSON reader and a checker for the JSON Schema keywords `message.schema.json` uses
//! (`type`, `required`, `properties`, `enum`, `const`, `minimum`, `maximum`, `dependentRequired`,
//! `additionalProperties`), so every message the app builds is checked against the schema file the blueprint is
//! checked against too (scripts/check-blueprints). Any other keyword in the schema fails the test: the checker must
//! learn it first.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64, bool),
    Str(String),
    Arr(Vec<Json>),
    Obj(BTreeMap<String, Json>),
}

impl Json {
    pub fn get(&self, k: &str) -> Option<&Json> {
        match self {
            Json::Obj(m) => m.get(k),
            _ => None,
        }
    }

    pub fn num(&self) -> Option<f64> {
        match self {
            Json::Num(n, _) => Some(*n),
            _ => None,
        }
    }
}

pub fn parse(s: &str) -> Option<Json> {
    let mut p = P { b: s.as_bytes(), i: 0 };
    let v = p.value()?;
    p.ws();
    (p.i == p.b.len()).then_some(v)
}

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl P<'_> {
    fn ws(&mut self) {
        while self.i < self.b.len() && b" \t\r\n".contains(&self.b[self.i]) {
            self.i += 1;
        }
    }

    fn eat(&mut self, c: u8) -> bool {
        self.ws();
        let ok = self.b.get(self.i) == Some(&c);
        self.i += usize::from(ok);
        ok
    }

    fn lit(&mut self, w: &str, v: Json) -> Option<Json> {
        self.b[self.i..].starts_with(w.as_bytes()).then(|| {
            self.i += w.len();
            v
        })
    }

    fn value(&mut self) -> Option<Json> {
        self.ws();
        match *self.b.get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut m = BTreeMap::new();
                if self.eat(b'}') {
                    return Some(Json::Obj(m));
                }
                loop {
                    self.ws();
                    let Json::Str(k) = self.string()? else { return None };
                    if !self.eat(b':') {
                        return None;
                    }
                    let v = self.value()?;
                    if m.insert(k, v).is_some() {
                        return None; // a key twice
                    }
                    if self.eat(b'}') {
                        return Some(Json::Obj(m));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut a = Vec::new();
                if self.eat(b']') {
                    return Some(Json::Arr(a));
                }
                loop {
                    a.push(self.value()?);
                    if self.eat(b']') {
                        return Some(Json::Arr(a));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            b'"' => self.string(),
            b't' => self.lit("true", Json::Bool(true)),
            b'f' => self.lit("false", Json::Bool(false)),
            b'n' => self.lit("null", Json::Null),
            _ => self.number(),
        }
    }

    fn string(&mut self) -> Option<Json> {
        if self.b.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut s = String::new();
        loop {
            let c = *self.b.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => return Some(Json::Str(s)),
                b'\\' => {
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    s.push(match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'n' => '\n',
                        b't' => '\t',
                        _ => return None,
                    });
                }
                c if c < 0x20 => return None,
                _ => {
                    // UTF-8 passes through byte by byte
                    let start = self.i - 1;
                    let len = match c {
                        0..0x80 => 1,
                        0xE0..0xF0 => 3,
                        0xF0.. => 4,
                        _ => 2,
                    };
                    s.push_str(std::str::from_utf8(self.b.get(start..start + len)?).ok()?);
                    self.i = start + len;
                }
            }
        }
    }

    fn number(&mut self) -> Option<Json> {
        let start = self.i;
        while self.i < self.b.len() && b"-+.eE0123456789".contains(&self.b[self.i]) {
            self.i += 1;
        }
        let t = std::str::from_utf8(&self.b[start..self.i]).ok()?;
        // JSON: no leading zeros, a digit on both sides of the point
        let digits = t.trim_start_matches('-');
        let int = digits.split(['.', 'e', 'E']).next()?;
        if int.is_empty() || (int.len() > 1 && int.starts_with('0')) || t.ends_with('.') {
            return None;
        }
        let integer = !t.contains(['.', 'e', 'E']);
        Some(Json::Num(t.parse().ok()?, integer))
    }
}

const KNOWN: [&str; 15] = ["$schema", "$id", "title", "description", "type", "required", "properties", "enum", "const",
                           "minimum", "maximum", "dependentRequired", "additionalProperties", "examples", "$comment"];

/// `Err` names the first rule `v` breaks (or a keyword the checker doesn't know).
pub fn check(schema: &Json, v: &Json) -> Result<(), String> {
    let Json::Obj(s) = schema else { return Err("a schema is an object".into()) };
    if let Some(k) = s.keys().find(|k| !KNOWN.contains(&k.as_str())) {
        return Err(format!("the checker doesn't know `{k}`"));
    }
    if let Some(Json::Str(t)) = s.get("type") {
        let ok = match (t.as_str(), v) {
            ("object", Json::Obj(_)) | ("array", Json::Arr(_)) | ("string", Json::Str(_)) => true,
            ("boolean", Json::Bool(_)) | ("null", Json::Null) | ("number", Json::Num(..)) => true,
            ("integer", Json::Num(_, int)) => *int,
            _ => false,
        };
        if !ok {
            return Err(format!("{v:?} is not {t}"));
        }
    }
    if let Some(c) = s.get("const")
        && c != v
    {
        return Err(format!("{v:?} is not {c:?}"));
    }
    if let Some(Json::Arr(e)) = s.get("enum")
        && !e.contains(v)
    {
        return Err(format!("{v:?} is not one of {e:?}"));
    }
    if let (Some(n), Some(min)) = (v.num(), s.get("minimum").and_then(Json::num))
        && n < min
    {
        return Err(format!("{n} < {min}"));
    }
    if let (Some(n), Some(max)) = (v.num(), s.get("maximum").and_then(Json::num))
        && n > max
    {
        return Err(format!("{n} > {max}"));
    }
    let Json::Obj(o) = v else { return Ok(()) };
    if let Some(Json::Arr(req)) = s.get("required") {
        for r in req {
            if let Json::Str(r) = r
                && !o.contains_key(r)
            {
                return Err(format!("`{r}` is missing"));
            }
        }
    }
    if let Some(Json::Obj(dep)) = s.get("dependentRequired") {
        for (k, needs) in dep {
            if let (true, Json::Arr(needs)) = (o.contains_key(k), needs) {
                for n in needs {
                    if let Json::Str(n) = n
                        && !o.contains_key(n)
                    {
                        return Err(format!("`{k}` without `{n}`"));
                    }
                }
            }
        }
    }
    let props = match s.get("properties") {
        Some(Json::Obj(p)) => Some(p),
        _ => None,
    };
    for (k, val) in o {
        match props.and_then(|p| p.get(k)) {
            Some(sub) => check(sub, val).map_err(|e| format!("`{k}`: {e}"))?,
            None if s.get("additionalProperties") == Some(&Json::Bool(false)) => {
                return Err(format!("`{k}` is not in the schema"));
            }
            None => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_json() {
        assert_eq!(parse(r#"{"a":[1,-2.5,true,null,"x\"y"]}"#).unwrap().get("a"),
                   Some(&Json::Arr(vec![Json::Num(1.0, true), Json::Num(-2.5, false), Json::Bool(true), Json::Null,
                                        Json::Str("x\"y".into())])));
        for bad in ["{", r#"{"a":1,}"#, "01", "1.", r#"{"a":1,"a":2}"#, "[1 2]", "tru"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn an_unknown_keyword_fails() {
        let s = parse(r#"{"type":"object","pattern":"x"}"#).unwrap();
        assert!(check(&s, &parse("{}").unwrap()).is_err());
    }
}
