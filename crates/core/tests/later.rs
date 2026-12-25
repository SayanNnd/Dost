use std::cell::RefCell;

use dost_core::{
    LocalBoxFuture, Result,
    later::{Later, Store, Task},
};

struct Memory(RefCell<Vec<Task>>);

impl Store for Memory {
    fn load(&self) -> LocalBoxFuture<'_, Result<Vec<Task>>> {
        Box::pin(async { Ok(self.0.borrow().clone()) })
    }

    fn save(&self, list: Vec<Task>) -> LocalBoxFuture<'_, Result<()>> {
        *self.0.borrow_mut() = list;
        Box::pin(async { Ok(()) })
    }
}

fn make() -> Later {
    Later::new(Memory(RefCell::default()))
}

fn at(time: &str) -> i64 {
    chrono::NaiveDateTime::parse_from_str(time, "%Y-%m-%dT%H:%M").unwrap().and_local_timezone(chrono::Local).unwrap().timestamp_millis()
}

fn now() -> i64 {
    at("2026-12-25T10:00")
}

#[tokio::test]
async fn gives_a_task_back_one_time_when_its_time_comes() {
    let later = make();
    later.add("pay the bill", "2026-12-25T18:30", None, now()).await.unwrap();
    assert_eq!(later.take_due(now()).await.unwrap(), []);
    assert_eq!(later.take_due(at("2026-12-25T18:30")).await.unwrap()[0].task, "pay the bill");
    assert_eq!(later.list().await.unwrap(), []);
}

#[tokio::test]
async fn a_daily_task_moves_to_the_next_day_after_the_last_missed_one() {
    let later = make();
    later.add("attendance", "2026-12-25T11:00", Some("daily"), now()).await.unwrap();
    assert_eq!(later.take_due(at("2026-12-28T12:00")).await.unwrap().len(), 1);
    assert_eq!(later.list().await.unwrap()[0].at, at("2026-12-29T11:00"));
}

#[tokio::test]
async fn refuses_the_past_times_that_are_not_times_and_unknown_ids() {
    let later = make();
    let add = async |at| later.add("x", at, None, now()).await.unwrap_err().to_string();
    assert!(add("2026-12-24T10:00").await.contains("past"));
    assert!(add("kal subah").await.contains("not valid"));
    assert!(later.remove("nope").await.unwrap_err().to_string().contains("no saved task"));
}

#[tokio::test]
async fn understands_the_same_times_as_javascript() {
    let later = make();
    let add = async |at| later.add("x", at, None, 0).await.unwrap().at;
    assert_eq!(add("2026-12-26").await, 1_798_243_200_000);
    assert_eq!(add("2026-12-26T18:30Z").await, 1_798_309_800_000);
    assert_eq!(add("2026-12-26T18:30+05:30").await, 1_798_290_000_000);
    for same in ["2026-12-26T18:30:00", "2026-12-26 18:30", "2026-12-26T18:30:00.000"] {
        assert_eq!(add(same).await, at("2026-12-26T18:30"), "{same}");
    }
}
