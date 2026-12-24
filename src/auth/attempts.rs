//! How often a password may be guessed: by one client, and by all of them together.
//!
//! The limit of a client keeps a guesser from locking out the household. It does not
//! stop somebody with many addresses, so there is a limit for all as well, and the last
//! part of that one is only for those who did not fail yet: such a phone gets in as long
//! as the guesser has no more than about twenty addresses. After a typo five are enough
//! to keep it out, until its failures are forgotten.

use std::collections::HashMap;

use super::client::Client;

/// Wrong passwords in a row that cost a client nothing.
const FREE_FAILURES: u32 = 5;
/// Pause after the last free failure; it doubles with every further one.
const FIRST_PAUSE_SECONDS: i64 = 5;
/// The longest pause of a client. One computer may well be four clients, with its
/// addresses of IPv4 and IPv6. They get less in this time than is forgiven to all.
const MAX_PAUSE_SECONDS: i64 = 300;
/// After this long without a wrong password a client starts anew. So long that it does
/// not pay to wait for it.
const FORGET_SECONDS: i64 = 3600;

/// Wrong passwords that all clients together have before they wait.
const FREE_TOGETHER: i64 = 60;
/// How many of those are only for clients that did not fail yet.
const FOR_THE_NEW: i64 = 20;
/// All together are forgiven one in this time, so in the long run it is also what they
/// get, however many they are.
const FORGIVE_SECONDS: i64 = 60;

#[derive(Default)]
pub struct Attempts {
    /// Those that failed lately. Everyone here cost one of the wrong passwords that all
    /// have together, so there are never more than `MOST_CLIENTS`.
    clients: HashMap<Client, Failures>,
    together: Together,
}

impl Attempts {
    /// Seconds until the client may try again; 0 when it may now.
    pub fn wait(&self, client: Client, now: i64) -> i64 {
        let failed = self.clients.get(&client).filter(|own| !own.is_over(now));
        let (own, most) = match failed {
            Some(own) => (own.wait(now), FREE_TOGETHER - FOR_THE_NEW),
            None => (0, FREE_TOGETHER),
        };
        own.max(self.together.wait(most, now))
    }

    pub fn failed(&mut self, client: Client, now: i64) {
        self.clients.retain(|_, own| !own.is_over(now));
        self.clients.entry(client).or_default().add(now);
        self.together.add(now);
    }

    /// Says nothing about the others: a guesser may be among them.
    pub fn succeeded(&mut self, client: Client) {
        self.clients.remove(&client);
    }
}

/// Wrong passwords of one client since its last right one.
#[derive(Default)]
struct Failures {
    count: u32,
    last: i64,
}

impl Failures {
    fn is_over(&self, now: i64) -> bool {
        now - self.last >= FORGET_SECONDS
    }

    fn add(&mut self, now: i64) {
        self.count = self.count.saturating_add(1);
        self.last = now;
    }

    fn wait(&self, now: i64) -> i64 {
        let Some(paid) = self.count.checked_sub(FREE_FAILURES) else {
            return 0;
        };
        let pause = (FIRST_PAUSE_SECONDS << paid.min(10)).min(MAX_PAUSE_SECONDS);
        let since = now - self.last;
        // A clock set back must not lock anybody out until it catches up.
        if (0..pause).contains(&since) {
            pause - since
        } else {
            0
        }
    }
}

/// Wrong passwords of all clients that were not forgiven yet.
#[derive(Default)]
struct Together {
    count: i64,
    /// When the last one was forgiven.
    since: i64,
}

impl Together {
    fn forgiven(&self, now: i64) -> i64 {
        ((now - self.since) / FORGIVE_SECONDS).clamp(0, self.count)
    }

    fn add(&mut self, now: i64) {
        let forgiven = self.forgiven(now);
        self.count -= forgiven;
        self.since += forgiven * FORGIVE_SECONDS;
        // With none left the time runs from now on, and so it does after the clock was
        // set back.
        if self.count == 0 || now < self.since {
            self.since = now;
        }
        self.count += 1;
    }

    /// Seconds until there are fewer than `most`.
    fn wait(&self, most: i64, now: i64) -> i64 {
        // As with one client: a clock set back must not lock anybody out.
        if now < self.since {
            return 0;
        }
        let above = self.count - most + 1;
        (above * FORGIVE_SECONDS - (now - self.since)).max(0)
    }
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use axum::http::HeaderMap;

    use super::*;

    const START: i64 = 1_800_000_000;
    const HOUR: i64 = 3600;
    const DAY: i64 = 24 * HOUR;
    const MOST_CLIENTS: i64 = FREE_TOGETHER + FORGET_SECONDS / FORGIVE_SECONDS;

    fn client(number: i64) -> Client {
        let address = Ipv4Addr::from(u32::try_from(number).expect("a small number"));
        Client::new(Some(address.into()), &HeaderMap::new(), false)
    }

    /// How many passwords they try in `seconds`, each as soon as it may. `look` is called
    /// every now and then, after them.
    fn guess(clients: i64, seconds: i64, look: impl Fn(&Attempts, i64)) -> i64 {
        let mut attempts = Attempts::default();
        let mut tried = 0;
        for now in (START..START + seconds).step_by(5) {
            for guesser in (1..=clients).map(client) {
                while attempts.wait(guesser, now) == 0 {
                    attempts.failed(guesser, now);
                    tried += 1;
                }
            }
            look(&attempts, now);
        }
        tried
    }

    #[test]
    fn pauses_grow_to_five_minutes_and_no_further() {
        let mut attempts = Attempts::default();
        let (phone, mut now) = (client(1), START);
        for _ in 0..FREE_FAILURES {
            assert_eq!(attempts.wait(phone, now), 0);
            attempts.failed(phone, now);
        }
        for pause in [5, 10, 20, 40, 80, 160, 300, 300] {
            assert_eq!(attempts.wait(phone, now), pause);
            assert_eq!(attempts.wait(phone, now + pause - 1), 1);
            now += pause;
            assert_eq!(attempts.wait(phone, now), 0);
            attempts.failed(phone, now);
        }
        // The clock was set back.
        assert_eq!(attempts.wait(phone, now - 7200), 0);
        attempts.succeeded(phone);
        assert_eq!(attempts.wait(phone, now), 0);
    }

    #[test]
    fn failures_are_forgotten_after_a_quiet_time() {
        let mut attempts = Attempts::default();
        for _ in 0..FREE_FAILURES {
            attempts.failed(client(1), START);
        }
        let later = START + FORGET_SECONDS;
        for _ in 1..FREE_FAILURES {
            attempts.failed(client(1), later);
        }
        assert_eq!(attempts.wait(client(1), later), 0);
    }

    #[test]
    fn a_guesser_does_not_keep_out_a_phone() {
        let phone = client(1000);
        for guessers in [1, 4, 20] {
            guess(guessers, 6 * HOUR, |attempts, now| {
                assert_eq!(attempts.wait(phone, now), 0, "{guessers} guessers");
            });
        }
        // Even with a typo, when it is one computer with a few addresses.
        guess(4, 6 * HOUR, |attempts, now| {
            let mut attempts = Attempts {
                clients: HashMap::new(),
                together: Together {
                    ..attempts.together
                },
            };
            attempts.failed(phone, now);
            assert!(attempts.wait(phone, now) <= FORGIVE_SECONDS);
        });
    }

    /// So many clients failed that all have to wait.
    fn all_used_up() -> Attempts {
        let mut attempts = Attempts::default();
        for guesser in (1..=FREE_TOGETHER).map(client) {
            attempts.failed(guesser, START);
        }
        assert_eq!(attempts.wait(client(1000), START), FORGIVE_SECONDS);
        attempts
    }

    #[test]
    fn who_gets_in_forgives_nothing_to_the_others() {
        let mut attempts = all_used_up();
        attempts.succeeded(client(1));
        assert_eq!(attempts.wait(client(1), START), FORGIVE_SECONDS);
        assert_eq!(attempts.wait(client(1000), START), FORGIVE_SECONDS);
    }

    #[test]
    fn a_clock_set_back_locks_nobody_out() {
        let mut attempts = all_used_up();
        for earlier in [START - 1, START - HOUR] {
            assert_eq!(attempts.wait(client(1000), earlier), 0);
        }
        // From the next wrong password on the limit holds by the new time.
        attempts.failed(client(1000), START - HOUR);
        assert!(attempts.wait(client(1001), START - HOUR) > 0);
    }

    #[test]
    fn however_many_guess_they_get_one_attempt_a_minute() {
        let alone = guess(1, DAY, |_, _| {});
        assert!(alone < 300, "{alone} attempts of one client in a day");
        for guessers in [2, 5, 20, 200] {
            let tried = guess(guessers, 6 * HOUR, |_, _| {});
            let most = FREE_TOGETHER + 6 * HOUR / FORGIVE_SECONDS;
            assert!(tried <= most, "{tried} attempts of {guessers} in six hours");
        }
        // Waiting until it is forgotten brings less than going on.
        for burst in 1..12 {
            let mut attempts = Attempts::default();
            let (mut now, mut tried) = (START, 0);
            while now < START + DAY {
                for _ in 0..burst {
                    now += attempts.wait(client(1), now);
                    attempts.failed(client(1), now);
                    tried += 1;
                }
                now += FORGET_SECONDS;
            }
            assert!(tried <= alone, "{tried} attempts in bursts of {burst}");
        }
    }

    #[test]
    fn a_flood_of_addresses_takes_no_memory() {
        let mut attempts = Attempts::default();
        let mut tried = 0;
        for second in 0..6 * HOUR {
            let guesser = client(second);
            if attempts.wait(guesser, START + second) == 0 {
                attempts.failed(guesser, START + second);
                tried += 1;
            }
            assert!(attempts.clients.len() <= usize::try_from(MOST_CLIENTS).expect("small"));
        }
        assert!(
            tried <= FREE_TOGETHER + 6 * HOUR / FORGIVE_SECONDS,
            "{tried}"
        );
    }
}
