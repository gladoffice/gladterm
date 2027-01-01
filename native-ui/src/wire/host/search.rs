//! A search in the files of a host. It has a connection of its own.
use super::{Files, HostPath, LONGEST, invalid};
use gladterm_control::files::{Cut, MATCHES, MATCHES_PAGE, Match, Matches, Request, Search};
use std::{io, ops::Range};

pub struct Found {
    pub path: HostPath,
    /// Counted from 1.
    pub line: usize,
    /// Characters before the match in its line.
    pub column: usize,
    pub text: String,
    /// The bytes of `text` that match.
    pub matched: Range<usize>,
}

pub struct Ended {
    pub skipped: usize,
    pub cut: Option<Cut>,
}

fn check(found: Match) -> io::Result<Found> {
    let matched = found.start..found.end;
    if found.path.len() > LONGEST
        || found.text.len() > LONGEST
        || found.text.get(matched.clone()).is_none()
    {
        return Err(invalid());
    }
    Ok(Found {
        path: HostPath(found.path),
        line: found.line,
        column: found.column,
        text: found.text,
        matched,
    })
}

impl Files {
    /// Ask for one page after the other, so that typed characters come between
    /// them. Dropping this ends the search on the host.
    pub async fn search(
        mut self,
        what: Search,
        mut page: impl FnMut(Vec<Found>),
    ) -> io::Result<Ended> {
        let mut answer: Matches = self.ask(&Request::Search(what)).await?;
        let mut count = 0;
        loop {
            count += answer.matches.len();
            if answer.matches.len() > MATCHES_PAGE || count > MATCHES {
                return Err(invalid());
            }
            let found: io::Result<Vec<_>> = answer.matches.into_iter().map(check).collect();
            page(found?);
            if !answer.more {
                return Ok(Ended {
                    skipped: answer.skipped,
                    cut: answer.cut,
                });
            }
            answer = self.ask(&Request::Matches).await?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::tests::host, *};

    #[test]
    fn a_host_cannot_send_endless_matches_or_a_wrong_range() {
        let run = |matches: Vec<Match>, pages: usize| {
            let answer = |more| {
                let matches = matches.iter().map(|m| Match {
                    path: m.path.clone(),
                    text: m.text.clone(),
                    ..*m
                });
                serde_json::to_string(&Matches {
                    matches: matches.collect(),
                    more,
                    ..Matches::default()
                })
                .unwrap()
                    + "\n"
            };
            let answers: String = (1..=pages).map(|page| answer(page < pages)).collect();
            async_io::block_on(async {
                let (files, _peer) = host(&answers);
                let mut count = 0;
                let end = files.search(Search::default(), |found| count += found.len());
                end.await.map(|_| count)
            })
        };
        let hit = |text: &str, start, end| Match {
            path: "a".into(),
            line: 1,
            column: 0,
            text: text.into(),
            start,
            end,
        };
        let page = |count| (0..count).map(|_| hit("é", 0, 2)).collect::<Vec<_>>();
        let pages = MATCHES / MATCHES_PAGE;
        assert_eq!(run(page(MATCHES_PAGE), pages).unwrap(), MATCHES);
        assert!(run(page(MATCHES_PAGE), pages + 1).is_err());
        assert!(run(page(MATCHES_PAGE + 1), 1).is_err());
        for (start, end) in [(0, 1), (0, 3), (2, 0)] {
            assert!(run(vec![hit("é", start, end)], 1).is_err());
        }
        assert!(run(vec![hit(&"a".repeat(LONGEST + 1), 0, 1)], 1).is_err());
    }
}
