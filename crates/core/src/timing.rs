//! How long the parts of a step take, for the report about problems and for the evaluation. Only names and milliseconds, never what Dost saw.
//! All of Dost runs on one thread, so the parts need no way to the window: they call `part`.
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

use crate::{
    engine::{Emit, Event},
    rt::clock,
};

pub const PICTURE: &str = "picture";
pub const LOOK: &str = "look";
pub const RISK: &str = "risk check";
pub const ACTION: &str = "driver action";
pub const STILL: &str = "wait until still";
/// All of them, in the order of a step in a picture. Each step has its own times, unlike "first action".
pub const PARTS: [&str; 5] = [RISK, PICTURE, LOOK, ACTION, STILL];

type Listener = Weak<dyn Fn(Event)>;
thread_local!(static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) });

/// The newest engine gets the times, for as long as it is there.
pub fn listen(emit: &Emit) {
    LISTENER.with(|l| l.replace(Some(Rc::downgrade(emit))));
}

/// Does the work and tells how long it took. Work that a stop drops tells nothing.
pub async fn part<T>(name: &'static str, work: impl Future<Output = T>) -> T {
    let start = clock();
    let done = work.await;
    let emit = LISTENER.with(|l| l.borrow().as_ref().and_then(Weak::upgrade));
    if let Some(emit) = emit {
        emit(Event::Timing((name, (clock() - start).round() as u64)));
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_part_tells_its_name_and_its_time_only_while_somebody_listens() {
        let heard = Rc::new(RefCell::new(Vec::new()));
        let told = heard.clone();
        let emit: Emit = Rc::new(move |event| {
            if let Event::Timing(timing) = event {
                told.borrow_mut().push(timing);
            }
        });
        listen(&emit);
        let work = async {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            7
        };
        assert_eq!(part(LOOK, work).await, 7);
        drop(emit);
        part(ACTION, async {}).await;
        let heard = heard.borrow();
        assert!(heard.len() == 1 && heard[0].0 == LOOK && heard[0].1 >= 15, "{heard:?}");
    }
}
