use std::collections::VecDeque;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use crate::client::policy::{Capacity, Policy, WaitingTask};
use crate::client::recording::{Counters, TaskRecord};
use crate::client::workload::{CPU_BUDGET, NUM_WORKERS, Task};
use crate::engine::Pool;

const MAX_FRONT_BYPASSES: usize = 6;

/// Uses First Fit while limiting how often the oldest waiting job is bypassed.
#[derive(Default)]
pub(crate) struct Solution {
    q: VecDeque<WaitingTask>,
    front_bypasses: usize,
}

impl Policy for Solution {
    fn push(&mut self, j: WaitingTask) {
        self.q.push_back(j); // new jobs go to the back of the line
    }

    fn pop(&mut self, free: Capacity, _now: Duration) -> Option<WaitingTask> {
        if free.slots == 0 {
            return None;
        }

        if free.fits(self.q.front()?) {
            self.front_bypasses = 0;
            return self.q.pop_front();
        }

        if self.front_bypasses >= MAX_FRONT_BYPASSES {
            return None;
        }

        let later_index = self.q.iter().skip(1).position(|job| free.fits(job))?;
        let job = self.q.remove(later_index + 1)?;
        self.front_bypasses += 1;
        Some(job)
    }

    fn len(&self) -> usize {
        self.q.len()
    }
}

// the engine was missing some stuff so i put it all here, way easier to find :)
impl Solution {
    pub(crate) fn on_dispatch(counters: &mut Counters, task: &Task) {
        counters.dispatched += 1;
        counters.workers_reserved += 1;
        counters.cpu_reserved += task.cpu_cost;

        counters.peak_workers = counters.peak_workers.max(counters.workers_reserved);
        counters.peak_cpu = counters.peak_cpu.max(counters.cpu_reserved);
    }

    pub(crate) fn on_start(counters: &mut Counters, _task: &Task) {
        counters.started += 1;
    }

    pub(crate) fn free_cap(counters: &Counters) -> Capacity {
        Capacity {
            slots: NUM_WORKERS - counters.workers_reserved,
            budget: CPU_BUDGET - counters.cpu_reserved,
        }
    }

    pub(crate) fn should_stop(
        _counters: &Counters,
        queue_empty: bool,
        arrivals_closed: bool,
    ) -> bool {
        queue_empty && arrivals_closed
    }

    pub(crate) fn run_worker(
        worker_id: usize,
        receiver: Arc<Mutex<mpsc::Receiver<WaitingTask>>>,
        pool: Arc<Pool>,
    ) -> Vec<TaskRecord> {
        let mut records = Vec::new();
        loop {
            // Release the receiver lock before starting the job.
            let next_job = {
                let receiver = receiver.lock().unwrap();
                receiver.recv()
            };
            let Ok(job) = next_job else {
                break;
            };

            let task = job.task;
            let start = pool.start_task(worker_id, &task);
            task.run();
            let finish = pool.finish_task(worker_id, &task);
            records.push(TaskRecord {
                id: task.id,
                kind: task.kind,
                worker_id,
                cpu_cost: task.cpu_cost,
                requested_duration_ms: task.duration_ms,
                arrival: job.arrived_at,
                start: start - pool.origin(),
                finish: finish - pool.origin(),
            });
        }
        records
    }
}
