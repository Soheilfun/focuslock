/// Command-line options, compatible with both PowerShell-style (`-Work 45 -Start`)
/// and standard GNU-style (`--work 45 --start`) flags.
#[derive(Debug, Clone)]
pub struct CliArgs {
    pub work: u32,
    pub break_min: u32,
    pub cycles: u32,
    pub start: bool,
    pub unlock: String,
    pub skip_word: String,
}

impl Default for CliArgs {
    fn default() -> Self {
        Self {
            work: 0,
            break_min: 0,
            cycles: 0,
            start: false,
            unlock: "unlock".to_string(),
            skip_word: "skip".to_string(),
        }
    }
}

impl CliArgs {
    pub fn parse() -> Self {
        Self::parse_from(std::env::args().skip(1))
    }

    pub fn parse_from<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut out = Self::default();
        let raw: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
        let mut i = 0;

        while i < raw.len() {
            let token = raw[i].as_str();
            let stripped = token.trim_start_matches('-');
            if stripped.len() == token.len() {
                i += 1;
                continue;
            }

            let (name, inline_val) = match stripped.split_once('=') {
                Some((k, v)) => (k, Some(v)),
                None => (stripped, None),
            };
            let key = name.to_ascii_lowercase().replace('-', "");

            let next_val = |idx: &mut usize| -> Option<String> {
                if let Some(v) = inline_val {
                    return Some(v.to_string());
                }
                if *idx + 1 < raw.len() {
                    *idx += 1;
                    return Some(raw[*idx].clone());
                }
                None
            };

            match key.as_str() {
                "work" => {
                    if let Some(v) = next_val(&mut i) {
                        if let Ok(n) = v.parse::<u32>() {
                            out.work = n;
                        }
                    }
                }
                "break" => {
                    if let Some(v) = next_val(&mut i) {
                        if let Ok(n) = v.parse::<u32>() {
                            out.break_min = n;
                        }
                    }
                }
                "cycles" => {
                    if let Some(v) = next_val(&mut i) {
                        if let Ok(n) = v.parse::<u32>() {
                            out.cycles = n;
                        }
                    }
                }
                "start" => {
                    if let Some(v) = inline_val {
                        out.start = matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes");
                    } else {
                        out.start = true;
                    }
                }
                "unlock" => {
                    if let Some(v) = next_val(&mut i) {
                        // An empty unlock word disables typing-to-quit, the
                        // same as --skip-word "" disables skipping.
                        out.unlock = v;
                    }
                }
                "skipword" => {
                    if let Some(v) = next_val(&mut i) {
                        out.skip_word = v;
                    }
                }
                _ => {}
            }

            i += 1;
        }

        out
    }
}

#[cfg(test)]
mod tests {
    use super::CliArgs;

    #[test]
    fn parses_powershell_and_gnu_flags() {
        let ps = CliArgs::parse_from([
            "-Work", "45", "-Break", "10", "-Cycles", "3", "-Start", "-SkipWord", "",
        ]);
        assert_eq!(ps.work, 45);
        assert_eq!(ps.break_min, 10);
        assert_eq!(ps.cycles, 3);
        assert!(ps.start);
        assert_eq!(ps.skip_word, "");

        let gnu = CliArgs::parse_from(["--work=50", "--break", "10", "--unlock", "exit"]);
        assert_eq!(gnu.work, 50);
        assert_eq!(gnu.break_min, 10);
        assert_eq!(gnu.unlock, "exit");
        assert!(!gnu.start);
    }

    #[test]
    fn empty_unlock_word_disables_typing_to_quit() {
        let args = CliArgs::parse_from(["--unlock", ""]);
        assert_eq!(args.unlock, "");

        let inline = CliArgs::parse_from(["--unlock="]);
        assert_eq!(inline.unlock, "");
    }
}
