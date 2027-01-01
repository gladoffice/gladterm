//! A search in the files of a host. It has a connection of its own.
use super::{Files, HostPath, LONGEST, invalid};
use crate::wire::within;
use gladterm_control::files::{
    Cut, LONGEST_REQUEST, MATCHES, MATCHES_PAGE, Match, Matches, Request, Search,
};
use std::{
    io,
    ops::Range,
    time::{Duration, Instant},
};

/// Seconds for the whole search. The host itself stops after 60.
const LONGEST_SEARCH: u64 = 90;

pub struct Found {
    pub path: HostPath,
    pub folder: bool,
    /// Counted from 1, or 0 for a name.
    pub line: usize,
    /// Bytes before the match in its line.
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
        folder: found.folder,
        line: found.line,
        column: found.column,
        text: found.text,
        matched,
    })
}

impl Files {
    /// Ask for one page after the other, so that typed characters come between
    /// them. Dropping this ends the search on the host.
    pub async fn search(self, what: Search, page: impl FnMut(Vec<Found>)) -> io::Result<Ended> {
        self.search_for(LONGEST_SEARCH, what, page).await
    }

    async fn search_for(
        mut self,
        seconds: u64,
        what: Search,
        mut page: impl FnMut(Vec<Found>),
    ) -> io::Result<Ended> {
        let request = Request::Search(what);
        // The host would leave without a word.
        if serde_json::to_vec(&request)?.len() as u64 >= LONGEST_REQUEST {
            return Err(io::Error::other("Query too complex. Try a shorter search."));
        }
        let end = Instant::now() + Duration::from_secs(seconds);
        let pages = async { self.pages(&request, &mut page).await };
        match within(seconds, pages).await {
            Err(error) if error.kind() == io::ErrorKind::TimedOut && Instant::now() >= end => {
                Ok(Ended {
                    skipped: 0,
                    cut: Some(Cut::Time),
                })
            }
            ended => ended,
        }
    }

    async fn pages(
        &mut self,
        request: &Request,
        page: &mut impl FnMut(Vec<Found>),
    ) -> io::Result<Ended> {
        let mut answer: Matches = self.ask(request).await?;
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
    fn a_host_that_never_ends_is_left_and_a_long_query_stays_here() {
        async_io::block_on(async {
            let page = serde_json::to_string(&Matches {
                more: true,
                ..Matches::default()
            });
            let (files, _peer) = host(&(page.unwrap() + "\n").repeat(3));
            let end = files.search_for(1, Search::default(), |_| ()).await;
            assert_eq!(end.unwrap().cut, Some(Cut::Time));
            let (files, _peer) = host("");
            let what = Search {
                query: "a".repeat(LONGEST_REQUEST as usize),
                ..Search::default()
            };
            let error = files.search(what, |_| ()).await.err().unwrap();
            assert!(error.to_string().starts_with("Query too complex"));
        });
    }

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
            folder: false,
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
