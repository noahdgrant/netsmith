//! The commands and flags of an earlier release that moved when the command line was grouped
//! under nouns (issue #1090). Each is an error that names the spelling to write, with the whole
//! line rewritten, and none is a second spelling that still runs (ADR 0001). `docs/MIGRATING.md`
//! and the guide's commands chapter have the same table.

/// A command line of an earlier release, in today's spelling.
#[derive(Debug, PartialEq, Eq)]
pub struct Moved {
    /// Each change, as the old spelling and the new one (`fab`, `board fab`).
    pub changes: Vec<(String, String)>,
    /// The whole line as it is written now, without the program's name.
    pub line: Vec<String>,
}

impl Moved {
    /// The error `netsmith` prints for it.
    pub fn message(&self) -> String {
        let mut text = String::new();
        for (old, new) in &self.changes {
            text.push_str(&format!("error: `{old}` is now `{new}`\n"));
        }
        text.push_str(&format!(
            "  write: netsmith {}\n  (the command line is grouped under nouns now; docs/MIGRATING.md lists every move)\n",
            self.line.join(" ")
        ));
        text
    }
}

/// The commands of the top level that moved, and where to: the new words, in order.
const COMMANDS: &[(&str, &[&str])] = &[
    ("init", &["project", "init"]),
    ("lock", &["project", "lock"]),
    ("check", &["board", "check"]),
    ("build", &["board", "build"]),
    ("fab", &["board", "fab"]),
    ("explain", &["board", "explain"]),
    ("compare", &["board", "compare"]),
    ("route", &["dev", "route"]),
    ("parity", &["dev", "parity"]),
    ("board3d", &["dev", "board3d"]),
    ("render", &["view", "3d"]),
    ("editor", &["view", "editor"]),
    ("part", &["import", "part"]),
    ("port", &["import", "port"]),
    ("kicad-libs", &["import", "kicad-libs"]),
    ("dxf", &["import", "dxf"]),
    ("case", &["import", "case"]),
];

/// The verbs of a moved group that were renamed too: the group's new words, the old verb and
/// what it is now (`dxf import` is `import dxf`, with no verb).
const VERBS: &[(&[&str], &str, &[&str])] = &[
    (&["import", "dxf"], "import", &[]),
    (&["import", "kicad-libs"], "import", &["libraries"]),
    (&["import", "case"], "import", &["model"]),
];

/// The flags that were renamed: the command (its new words), the old flag and the new one.
/// A flag with no new name takes a value that moves with it (`--json` is `--format json`).
const FLAGS: &[(&[&str], &str, &[&str])] = &[
    (&["layout"], "--into", &["--file"]),
    (&["routes"], "--into", &["--file"]),
    (&["layout", "export"], "--out", &["--kicad-pcb"]),
    (&["import", "port", "skeleton"], "--out", &["--write"]),
    (&["view", "3d"], "--out", &["--picture"]),
    (&["dev", "board3d"], "--json", &["--format", "json"]),
    (&["view", "editor-3d"], "--json", &["--format", "json"]),
];

/// The flags that were removed with nothing in their place: the command (its words) and the
/// flag. The line is written without it (`docs/MIGRATING.md`).
const DROPPED: &[(&[&str], &str)] = &[
    // `catalog check` reads the standard library's catalogs always (switch PR 2).
    (&["catalog", "check"], "--reset"),
];

/// The flags that were retired for one that takes another kind of value, on any command: the
/// old flag and its value, and what is written now. The line is written without the old flag
/// and its value, and so with the new flag's default (ADR 0134; `docs/MIGRATING.md`).
const RETIRED: &[(&str, &str, &str)] = &[(
    "--route-timeout",
    "--route-timeout SECS",
    "--route-budget UNITS, a count of the router's work and not seconds; without it the default budget applies",
)];

/// The commands that were removed with nothing in their place: the command's words and what
/// is done now (`docs/MIGRATING.md`).
const GONE: &[(&[&str], &str)] = &[(
    &["project", "migrate-offers"],
    "the language of the spec has no offers files: each catalog row names its order codes itself, and the examples' offers are folded into their rows (ADR 0156)",
)];

/// The error for a command line that runs a command of [`GONE`]; `None` for any other line.
pub fn gone(args: &[String]) -> Option<String> {
    let (words, now) = GONE.iter().find(|(words, _)| {
        args.len() >= words.len() && args.iter().zip(words.iter()).all(|(a, w)| a == w)
    })?;
    Some(format!(
        "error: `netsmith {}` was removed: {now}\n  (docs/MIGRATING.md says what to write now)\n",
        words.join(" ")
    ))
}

/// A flag, whether a value is in its old unit, the old spelling and the new one.
type RetiredValue = (&'static str, fn(&str) -> bool, &'static str, &'static str);

/// The flags whose value changed its unit, on any command: the flag, whether a value is in the
/// old unit, the old spelling and what is written now. A value in the old unit is dropped with
/// its flag, and so the flag's default applies (ADR 0152; `docs/MIGRATING.md`).
const RETIRED_VALUES: &[RetiredValue] = &[(
    "--place-budget",
    seconds_or_tries,
    "--place-budget SECS|TRIES",
    "--place-budget UNITS, a count of the placer's work and not seconds or tries; without it the default budget applies",
)];

/// Whether a place budget is written as before ADR 0152: seconds (`120s`, `2m`), tries
/// (`5tries`), or both joined by `+`. A bare number is a count today, and the parser refuses one
/// too small to be a budget of work.
fn seconds_or_tries(value: &str) -> bool {
    value.contains('+')
        || ["s", "m", "min", "try", "tries"].iter().any(|unit| {
            value
                .strip_suffix(unit)
                .is_some_and(|n| !n.is_empty() && n.parse::<f64>().is_ok())
        })
}

/// `args` (without the program's name) in today's spelling, when a command or a flag of it
/// moved; `None` when nothing did, and clap reads the line as it is.
pub fn moved(args: &[String]) -> Option<Moved> {
    let mut changes = Vec::new();
    let line = rewrite(args, &mut changes);
    (!changes.is_empty()).then_some(Moved { changes, line })
}

fn rewrite(args: &[String], changes: &mut Vec<(String, String)>) -> Vec<String> {
    let Some(first) = args.first() else {
        return Vec::new();
    };
    // `help fab` is `help board fab`.
    if first == "help" {
        let mut line = vec![first.clone()];
        line.extend(rewrite(&args[1..], changes));
        return line;
    }
    let rest = &args[1..];
    let mut words: Vec<String>;
    let mut tail: Vec<String> = rest.to_vec();
    match first.as_str() {
        "init" if tail.iter().any(|a| a == "--refresh") => {
            tail.retain(|a| a != "--refresh");
            changes.push(("init --refresh".into(), "project refresh".into()));
            words = vec!["project".into(), "refresh".into()];
        }
        "fab"
            if tail
                .iter()
                .any(|a| a == "--order" || a.starts_with("--order=")) =>
        {
            let at = tail
                .iter()
                .position(|a| a == "--order" || a.starts_with("--order="))
                .expect("found above");
            let flag = tail.remove(at);
            let name = match flag.strip_prefix("--order=") {
                Some(name) => Some(name.to_string()),
                None if at < tail.len() && !tail[at].starts_with('-') => Some(tail.remove(at)),
                None => None,
            };
            changes.push(("fab --order".into(), "project order".into()));
            words = vec!["project".into(), "order".into()];
            words.extend(name);
        }
        // `view` with a flag was the view of a running editor; `view` alone is the group's help.
        "view"
            if tail
                .first()
                .is_some_and(|a| a.starts_with('-') && a != "-h" && a != "--help") =>
        {
            changes.push(("view".into(), "view editor-3d".into()));
            words = vec!["view".into(), "editor-3d".into()];
        }
        name => match COMMANDS.iter().find(|(old, _)| *old == name) {
            Some((old, new)) => {
                words = new.iter().map(|w| w.to_string()).collect();
                changes.push((old.to_string(), new.join(" ")));
                if let Some((group, verb, now)) = VERBS.iter().find(|(group, verb, _)| {
                    **group == **new && tail.first().is_some_and(|a| a == verb)
                }) {
                    tail.remove(0);
                    let mut was = vec![*old, *verb];
                    was.retain(|w| !w.is_empty());
                    let mut is: Vec<&str> = group.to_vec();
                    is.extend(now.iter());
                    changes.pop();
                    changes.push((was.join(" "), is.join(" ")));
                    words.extend(now.iter().map(|w| w.to_string()));
                }
            }
            None => words = vec![first.clone()],
        },
    }
    // The verbs after the group, as far as a renamed flag's command goes (`layout export`).
    while let Some(next) = tail.first() {
        let reach = words.len() + 1;
        let leads = FLAGS
            .iter()
            .map(|(command, _, _)| *command)
            .chain(DROPPED.iter().map(|(command, _)| *command))
            .any(|command| {
                command.len() >= reach
                    && command[..reach - 1].iter().eq(words.iter())
                    && command[reach - 1] == next
            });
        if !leads {
            break;
        }
        words.push(tail.remove(0));
    }
    let mut out = Vec::new();
    let mut tail = tail.into_iter().peekable();
    while let Some(arg) = tail.next() {
        let (flag, value) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag.to_string(), Some(value)),
            _ => (arg.clone(), None),
        };
        if let Some((_, old, new)) = RETIRED.iter().find(|(f, _, _)| *f == flag) {
            changes.push((old.to_string(), new.to_string()));
            if value.is_none() {
                tail.next();
            }
            continue;
        }
        if let Some((_, _, old, new)) = RETIRED_VALUES.iter().find(|(f, is_old, _, _)| {
            *f == flag
                && value
                    .or(tail.peek().map(String::as_str))
                    .is_some_and(is_old)
        }) {
            changes.push((old.to_string(), new.to_string()));
            if value.is_none() {
                tail.next();
            }
            continue;
        }
        if let Some((command, old)) = DROPPED.iter().find(|(command, old)| {
            *old == flag
                && words
                    .iter()
                    .map(String::as_str)
                    .take(command.len())
                    .eq(command.iter().copied())
        }) {
            let command = command.join(" ");
            changes.push((format!("{command} {old}"), command));
            continue;
        }
        let renamed = FLAGS.iter().find(|(command, old, _)| {
            *old == flag
                && words
                    .iter()
                    .map(String::as_str)
                    .take(command.len())
                    .eq(command.iter().copied())
        });
        match renamed {
            Some((_, old, new)) => {
                changes.push((old.to_string(), new.join(" ")));
                match value {
                    Some(value) => {
                        out.extend(new[..new.len() - 1].iter().map(|w| w.to_string()));
                        out.push(format!("{}={value}", new[new.len() - 1]));
                    }
                    None => out.extend(new.iter().map(|w| w.to_string())),
                }
            }
            None => out.push(arg),
        }
    }
    words.extend(out);
    words
}

#[cfg(test)]
mod tests {
    use super::moved;

    fn line(args: &str) -> Option<(Vec<(String, String)>, String)> {
        let args: Vec<String> = args.split_whitespace().map(String::from).collect();
        moved(&args).map(|m| (m.changes, m.line.join(" ")))
    }

    fn now(args: &str) -> String {
        line(args).unwrap_or_else(|| panic!("{args}: not moved")).1
    }

    #[test]
    fn a_dropped_flag_is_left_out_of_the_line() {
        assert_eq!(
            line("catalog check --reset --format json"),
            Some((
                vec![("catalog check --reset".into(), "catalog check".into())],
                "catalog check --format json".into()
            ))
        );
        assert_eq!(line("project init --reset"), None);
    }

    #[test]
    fn a_removed_command_says_what_is_done_now() {
        let args: Vec<String> = ["project", "migrate-offers", "--check"]
            .map(String::from)
            .to_vec();
        let message = super::gone(&args).expect("migrate-offers is gone");
        assert!(message.starts_with("error: `netsmith project migrate-offers` was removed"));
        assert!(message.contains("docs/MIGRATING.md"));
        assert_eq!(
            super::gone(&["project".to_string(), "lock".to_string()]),
            None
        );
    }

    #[test]
    fn each_old_command_is_the_new_one_with_its_arguments() {
        for (old, new) in [
            ("init --name demo", "project init --name demo"),
            ("init --refresh", "project refresh"),
            ("lock --update a.nsm", "project lock --update a.nsm"),
            ("check a.nsm --strict", "board check a.nsm --strict"),
            ("build a.nsm --out out", "board build a.nsm --out out"),
            ("fab a.nsm --out out", "board fab a.nsm --out out"),
            (
                "fab --order devkit --offline",
                "project order devkit --offline",
            ),
            ("fab --order", "project order"),
            ("fab --order --out x", "project order --out x"),
            ("fab --order=devkit", "project order devkit"),
            ("explain r1 a.nsm", "board explain r1 a.nsm"),
            ("compare a b", "board compare a b"),
            (
                "route b.placed.json --turn 3",
                "dev route b.placed.json --turn 3",
            ),
            ("parity a b", "dev parity a b"),
            ("board3d a.nsm --json", "dev board3d a.nsm --format json"),
            ("render a.nsm --out a.png", "view 3d a.nsm --picture a.png"),
            ("render --out=a.png", "view 3d --picture=a.png"),
            ("editor --port 9000", "view editor --port 9000"),
            (
                "view --board X --json",
                "view editor-3d --board X --format json",
            ),
            (
                "part from-symbol a.kicad_sym U",
                "import part from-symbol a.kicad_sym U",
            ),
            (
                "port skeleton a.kicad_pcb --out src/b.nsm",
                "import port skeleton a.kicad_pcb --write src/b.nsm",
            ),
            (
                "port tables a.kicad_pcb --check",
                "import port tables a.kicad_pcb --check",
            ),
            ("kicad-libs import s f", "import kicad-libs libraries s f"),
            ("kicad-libs models f", "import kicad-libs models f"),
            (
                "dxf import case.dxf --write a.nsm",
                "import dxf case.dxf --write a.nsm",
            ),
            (
                "case import c.step --at -1",
                "import case model c.step --at -1",
            ),
            ("case place 1 0 0 0", "import case place 1 0 0 0"),
            ("help fab", "help board fab"),
        ] {
            assert_eq!(now(old), new, "{old}");
        }
    }

    #[test]
    fn a_renamed_flag_of_a_command_that_stayed_is_moved_too() {
        for (old, new) in [
            ("layout show --into a.nsm", "layout show --file a.nsm"),
            (
                "routes add-via --into=a.nsm --net GND",
                "routes add-via --file=a.nsm --net GND",
            ),
            (
                "layout export --out b.kicad_pcb",
                "layout export --kicad-pcb b.kicad_pcb",
            ),
            (
                "import port skeleton a --out b.nsm",
                "import port skeleton a --write b.nsm",
            ),
            ("view 3d --out a.png", "view 3d --picture a.png"),
            ("dev board3d --json", "dev board3d --format json"),
            ("view editor-3d --json", "view editor-3d --format json"),
        ] {
            assert_eq!(now(old), new, "{old}");
        }
    }

    #[test]
    fn the_changes_name_each_old_spelling_and_its_new_one() {
        let (changes, _) = line("dxf import a.dxf").unwrap();
        assert_eq!(changes, [("dxf import".into(), "import dxf".into())]);
        let (changes, _) = line("render --out a.png").unwrap();
        assert_eq!(
            changes,
            [
                ("render".into(), "view 3d".into()),
                ("--out".into(), "--picture".into())
            ]
        );
        let message = super::moved(&["fab".into(), "a.nsm".into()])
            .unwrap()
            .message();
        assert!(
            message.contains("`fab` is now `board fab`")
                && message.contains("write: netsmith board fab a.nsm")
                && message.contains("docs/MIGRATING.md"),
            "{message}"
        );
    }

    #[test]
    fn a_retired_flag_is_dropped_with_its_value_and_named_with_what_replaced_it() {
        for (old, new) in [
            (
                "board fab a.nsm --route-timeout 30 --out o",
                "board fab a.nsm --out o",
            ),
            ("dev route b.json --route-timeout=0", "dev route b.json"),
            ("fab --route-timeout 9", "board fab"),
        ] {
            assert_eq!(now(old), new, "{old}");
        }
        let message = super::moved(&[
            "board".into(),
            "fab".into(),
            "--route-timeout".into(),
            "5".into(),
        ])
        .unwrap()
        .message();
        assert!(
            message.contains("`--route-timeout SECS` is now `--route-budget UNITS")
                && message.contains("not seconds")
                && message.contains("write: netsmith board fab\n"),
            "{message}"
        );
    }

    #[test]
    fn a_place_budget_of_seconds_or_tries_is_dropped_and_named_with_its_new_unit() {
        for (old, new) in [
            (
                "board fab a.nsm --place-budget 120s --out o",
                "board fab a.nsm --out o",
            ),
            (
                "dev board3d a.nsm --place-budget=5tries",
                "dev board3d a.nsm",
            ),
            ("board fab --place-budget 90s+2tries", "board fab"),
            ("fab --place-budget 2m", "board fab"),
        ] {
            assert_eq!(now(old), new, "{old}");
        }
        // A count is today's spelling.
        for args in [
            "board fab --place-budget 50M",
            "board fab --place-budget none",
        ] {
            assert_eq!(line(args), None, "{args}");
        }
        let message = super::moved(&[
            "board".into(),
            "fab".into(),
            "--place-budget".into(),
            "120s".into(),
        ])
        .unwrap()
        .message();
        assert!(
            message.contains("`--place-budget SECS|TRIES` is now `--place-budget UNITS")
                && message.contains("not seconds or tries")
                && message.contains("write: netsmith board fab\n"),
            "{message}"
        );
    }

    #[test]
    fn a_line_in_todays_spelling_is_not_moved() {
        for args in [
            "",
            "--help",
            "view",
            "view --help",
            "view 3d --picture a.png",
            "board fab --out out",
            "layout export --kicad-pcb a.kicad_pcb",
            "layout show --file a.nsm",
            "board build --out out",
            "dev route b.placed.json --out o",
            "catalog refresh",
            "frobnicate",
            "help board",
        ] {
            assert_eq!(line(args), None, "{args}");
        }
    }
}
