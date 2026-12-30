use std::io::Write;
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::time::Duration;

enum Message {
    Line(String),
    Problem(String),
    /// Everything before this is written.
    Done(SyncSender<()>),
}

/// How many lines wait at most. More are lost: whoever reads them slowly must not stop the
/// server.
const WAITING: usize = 1_000;

static QUEUE: OnceLock<SyncSender<Message>> = OnceLock::new();

fn queue() -> &'static SyncSender<Message> {
    QUEUE.get_or_init(|| {
        let (queue, messages) = sync_channel(WAITING);
        // Without a thread, there is no log.
        let _ = std::thread::Builder::new()
            .name("log".to_owned())
            .spawn(move || write(&messages));
        queue
    })
}

/// `println!` would panic when nobody reads the output any more.
fn write(messages: &Receiver<Message>) {
    for message in messages {
        let _ = match message {
            Message::Line(text) => writeln!(std::io::stdout(), "{text}"),
            Message::Problem(text) => writeln!(std::io::stderr(), "{text}"),
            Message::Done(done) => {
                let _ = done.try_send(());
                Ok(())
            }
        };
    }
}

/// A time in milliseconds since 1970 as `2026-12-29 05:54:52`, in UTC.
#[expect(
    clippy::arithmetic_side_effects,
    clippy::integer_division,
    reason = "up to the year 9999, all of it is far from any limit"
)]
pub fn moment(time: i64) -> String {
    let seconds = time.clamp(0, 253_402_300_799_999).div_euclid(1000);
    let (days, of_day) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Years that begin in March, so that the day of a leap year is the last one
    let days = days + 719_468;
    let (era, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let (date, month, next) = (
        day - (153 * month + 2) / 5 + 1,
        (month + 2) % 12 + 1,
        i64::from(month >= 10),
    );
    format!(
        "{:04}-{month:02}-{date:02} {:02}:{:02}:{:02}",
        era * 400 + year + next,
        of_day / 3600,
        of_day / 60 % 60,
        of_day % 60,
    )
}

/// One line about a request, on the standard output.
pub fn line(text: &str) {
    let _ = queue().try_send(Message::Line(text.to_owned()));
}

/// One line about something that the owner should know, on the standard error.
pub fn problem(text: &str) {
    let _ = queue().try_send(Message::Problem(text.to_owned()));
}

/// Waits until all lines are written, but not for ever. Before the program ends.
pub fn finish() {
    let (done, written) = sync_channel(1);
    let mut message = Message::Done(done);
    // In steps of 10 milliseconds: 2 seconds until there is a place, and 2 for the rest.
    for _ in 0..200 {
        match queue().try_send(message) {
            Ok(()) => {
                let _ = written.recv_timeout(Duration::from_secs(2));
                return;
            }
            Err(TrySendError::Full(back)) => message = back,
            Err(TrySendError::Disconnected(_)) => return,
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::moment;

    #[test]
    fn a_moment_is_the_right_day() {
        for (seconds, text) in [
            (0, "1970-01-01 00:00:00"),
            (951_782_399, "2000-02-28 23:59:59"),
            (951_782_400, "2000-02-29 00:00:00"),
            (951_868_800, "2000-03-01 00:00:00"),
            (1_798_761_599, "2026-12-31 23:59:59"),
            (1_798_761_600, "2027-01-01 00:00:00"),
            (4_107_542_400, "2100-03-01 00:00:00"),
        ] {
            assert_eq!(moment(seconds * 1000), text);
        }
    }
}
