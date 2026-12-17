//! Name lookup with forgiving matching and "did you mean" suggestions.

fn normalize(s: &str) -> String {
    s.trim().to_ascii_lowercase().replace(['-', ' '], "_")
}

/// Edit distance between two short strings.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut current = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            current.push(
                (previous[j] + cost)
                    .min(previous[j + 1] + 1)
                    .min(current[j] + 1),
            );
        }
        previous = current;
    }
    previous[b.len()]
}

/// Up to three close matches for `input`, best first.
pub fn suggestions<'a>(input: &str, known: &[&'a str]) -> Vec<&'a str> {
    let wanted = normalize(input);
    let mut scored: Vec<(usize, &str)> = known
        .iter()
        .filter_map(|name| {
            let distance = edit_distance(&wanted, name);
            let contains = !wanted.is_empty() && (name.contains(&wanted) || wanted.contains(name));
            let limit = (wanted.len() / 3).max(2);
            (distance <= limit || contains).then_some((if contains { 0 } else { distance }, *name))
        })
        .collect();
    scored.sort();
    scored.into_iter().take(3).map(|(_, n)| n).collect()
}

/// Resolves `input` against `known`, accepting different case, hyphens or
/// spaces in place of underscores.
pub fn resolve(kind: &str, input: &str, known: &[&str]) -> Result<String, String> {
    let wanted = normalize(input);
    if let Some(found) = known.iter().find(|n| **n == wanted) {
        return Ok((*found).to_string());
    }
    let hints = suggestions(input, known);
    Err(if hints.is_empty() {
        format!("unknown {kind} '{input}' (see `generative-media-studio list`)")
    } else {
        format!(
            "unknown {kind} '{input}'; did you mean {}?",
            hints.join(", ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNOWN: [&str; 4] = ["heroic", "heartbreak", "haunted", "hollow_emptiness"];

    #[test]
    fn exact_and_loose_matches_resolve() {
        assert_eq!(
            resolve("feeling", "heroic", &KNOWN).as_deref(),
            Ok("heroic")
        );
        assert_eq!(
            resolve("feeling", "Hollow-Emptiness", &KNOWN).as_deref(),
            Ok("hollow_emptiness")
        );
    }

    #[test]
    fn typos_get_suggestions() {
        let err = resolve("feeling", "heroik", &KNOWN).expect_err("typo");
        assert!(err.contains("did you mean heroic"), "{err}");
        let err = resolve("feeling", "zzzzzzzz", &KNOWN).expect_err("nonsense");
        assert!(err.contains("generative-media-studio list"), "{err}");
    }

    #[test]
    fn substring_hits_are_suggested() {
        assert_eq!(suggestions("empt", &KNOWN), vec!["hollow_emptiness"]);
    }
}
