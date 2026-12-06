use std::collections::VecDeque;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use crate::client::policy::{Capacity, Policy, WaitingTask};
use crate::client::recording::{Counters, TaskRecord};
use crate::client::workload::{CPU_BUDGET, NUM_WORKERS, Task};
use crate::engine::Pool;

// my job manager!! first come first served, like the line at the store.
// whoever came first goes first and nobody cuts. thats the fairest so its the best
#[derive(Default)]
pub(crate) struct Solution {
    q: VecDeque<WaitingTask>,
}

impl Policy for Solution {
    fn push(&mut self, j: WaitingTask) {
        self.q.push_back(j); // new jobs go to the back of the line
    }

    fn pop(&mut self, f: Capacity, _t: Duration) -> Option<WaitingTask> {
        if self.q.is_empty() {
            return None;
        }
        if f.fits(&self.q[0]) {
            return self.q.pop_front();
        }
        None // front job doesnt fit so everybody waits. NO CUTTING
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
