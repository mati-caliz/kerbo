use super::tests::found;

const BASHISM_PREFIX: &str = "sc30";

// Las reglas de shell de antes de las de `Checks/Commands.hs` y `Analytics.hs`, que tienen sus
// propios fixtures.
const EARLIER_RULES: &[&str] = &[
    "sc2004", "sc2005", "sc2006", "sc2015", "sc2016", "sc2034", "sc2046", "sc2059", "sc2064", "sc2068",
    "sc2069", "sc2086", "sc2116", "sc2148", "sc2155", "sc2162", "sc2164", "sc2166", "sc2181", "sc2206",
    "sc2207", "sc2223",
];

macro_rules! fixture {
    ($name:literal) => {
        (
            include_str!(concat!("fixtures/", $name, ".sh")),
            include_str!(concat!("fixtures/", $name, ".shellcheck")),
        )
    };
}

const FIXTURES: &[(&str, &str)] = &[
    fixture!("commands"),
    fixture!("commands_sh"),
    fixture!("structure"),
    fixture!("structure_ksh"),
    fixture!("structure_sh"),
    fixture!("comparisons"),
    fixture!("control"),
    fixture!("command_shapes"),
    fixture!("equals"),
    fixture!("equals_sh"),
    fixture!("equals_dash"),
    fixture!("equals_ksh"),
    fixture!("command_details"),
    fixture!("command_details_sh"),
    fixture!("reachability"),
    fixture!("shell_notes"),
    fixture!("analytics"),
];

#[test]
fn checks_commands_words_and_sources_like_shellcheck() {
    for (script, shellcheck) in FIXTURES {
        let expected: Vec<String> = shellcheck.lines().map(str::to_owned).collect();
        let mut actual: Vec<String> = found(script)
            .into_iter()
            .filter(|(code, _, _)| {
                !code.starts_with(BASHISM_PREFIX) && !EARLIER_RULES.contains(&code.as_str())
            })
            .map(|(code, line, column)| format!("{line}:{column} {code}"))
            .collect();
        actual.sort_by_key(|entry| {
            let (position, code) = entry.split_once(' ').unwrap_or_default();
            let (line, column) = position.split_once(':').unwrap_or_default();
            (
                line.parse::<usize>().unwrap_or_default(),
                column.parse::<usize>().unwrap_or_default(),
                code.to_owned(),
            )
        });
        assert_eq!(actual, expected);
    }
}

const SINGLE_QUOTES_RULE: &str = "sc2016";

#[test]
fn warns_about_expansions_in_single_quotes_like_shellcheck() {
    let expected: Vec<String> = include_str!("fixtures/single_quotes.shellcheck")
        .lines()
        .map(str::to_owned)
        .collect();
    let actual: Vec<String> = found(include_str!("fixtures/single_quotes.sh"))
        .into_iter()
        .filter(|(code, _, _)| code == SINGLE_QUOTES_RULE)
        .map(|(code, line, column)| format!("{line}:{column} {code}"))
        .collect();
    assert_eq!(actual, expected);
}

const USE_BEFORE_DEFINITION_RULE: &str = "sc2218";

// Lo que da ShellCheck 0.11.0 en cada script: si avisa SC2218 en la llamada de la línea 2 o 3.
const USE_BEFORE_DEFINITION_CASES: &[(&str, bool)] = &[
    ("#!/bin/bash\nfoo\nfoo() { echo \"$1\"; }\n", true),
    ("#!/bin/bash\nfoo | grep x\nfoo() { echo \"$1\"; }\n", false),
    ("#!/bin/bash\nfoo\nfoo() { echo \"$1\"; }\ndate | cat\n", true),
    ("#!/bin/bash\n(date)\nfoo\nfoo() { echo \"$1\"; }\n", true),
    ("#!/bin/bash\nfoo\n(date)\nfoo() { echo \"$1\"; }\n", false),
    ("#!/bin/bash\nfoo\nfoo() { echo \"$1\"; }\n(date)\n", false),
    ("#!/bin/bash\nfoo\nfoo() { echo \"$1\"; }\nx=$(date)\n", false),
    (
        "#!/bin/bash\nfoo\nfoo() { echo \"$1\"; }\nbar() { (date); }\n",
        true,
    ),
    ("#!/bin/bash\nfoo\nfoo() { (date); }\n", true),
];

#[test]
fn warns_about_functions_used_before_their_definition_like_shellcheck() {
    for (script, warns) in USE_BEFORE_DEFINITION_CASES {
        let warned = found(script)
            .iter()
            .any(|(code, _, _)| code == USE_BEFORE_DEFINITION_RULE);
        assert_eq!(warned, *warns, "{script}");
    }
}
