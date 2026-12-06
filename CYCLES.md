# Development Cycles

## Cycle 1 — Fix dispatch-time budget reservation

### Problem

A job needs one slot for a work and it's budget from dispatch until it finished.
The original shceduler reserved the slot at dispatch and charged the budget only
when a worker started the job. 

### Evidence

- The original `cargo test --all-targets` run had 10 passed, 7 failed,
  and 1 ignored.
- The `engine::tests::budget_wait` test showed the manager dispatching
  two jobs that each cost 60 units despite a total budget of 100 units.

### Discourse

The manager can dispatch another job before a worker starts the one before.
During the gape, the job that happened before cost still shows available.
Dispatch is when the manager gives resources to a job so reserving the slot and
budget together gives the next dispatch decesion a more accurate view of what is free.

### Implementation

Moved the budget reservation and peak budget tracking to the dispatch.
When the worker starts now it only increments the started counter and when it completes
it releases the reservation.

### Testing and results

`dispatch_reserves_budget_before_start` checks that a dispatched 35-unit job reserves its budget while the started count is still zero. Before the fix,
it failed because dispatch reserved 0 units instead of 35. After the fix,
both this regression test and `engine::tests::budget_wait` passed.

## Cycle 2 — Fix premature shutdown

### Problem

The manager stops during a quite gap, 
even if there is mroe jobs that are scheduled to arrive.

### Discourse
The completed and the arrived counts can match during a gap. The counts only describe
jobs that are alread submitted. The producer closes arrivales when it submits it's last job
so that signal tells the manager when it can stop expecting new work.
The queue also has to be empty so that way every job that is submitted has been 
handed off to a worker.


### Implementation

Changed the shutdwon condition so that the manager only stops when arrivals
are closed and the there is nothing in the waiting queue.

### Testing and results

Both quiet-gap tests passed: `engine::tests::gap` and
`workers_accept_tasks_when_arrivals_are_slower_than_processing`.
These checks confirm that the manager still accepts jobs after earlier
jobs have finished.

## Cycle 3 — Let workers run concurrently

### Problem
The worker loop holds the shared reciever lock while running each job.
Other workers have to wait for that job to finish before reciving one.

### Discourse

Workers need the lock to recive a job from the shared channel. Once a worker already 
has a job it can run it indepndentyl. Releasing the lock at that point gives another a chance
to pick up a job while the first one runs.

Workers need the lock to receive a job from the shared channel. Once
a worker has its job, it can run it independently. Releasing the lock
at that point lets another worker pick up a job while the first one runs.

### Implementation
Scoped the reciver lock to a single recieve. Also added a regression test that checks
whether jobs on two different workess overlap in time.

Scoped the receiver lock to a single receive. Added a regression test
that checks whether jobs on two different workers overlap in time.

### Testing and results

- `cargo test workers_execute_jobs_concurrently`: test result: ok. 1 passed; 0 failed; 0 ignored;
- `cargo test --all-targets`: test result: ok. 19 passed; 0 failed; 1 ignored;

## Cycle 4 — Test First Fit scheduling

### Problem

The original scheduler only checked the oldest waiting job. If that job
needed 35 budget units and only 30 were available, the scheduler waited
even when a later 10-unit job could run.

### Discourse

I tried First Fit because choosing the earliest job that fits can put an
idle worker to use while a more expensive job waits. The trade-off is that
expensive jobs can be bypassed repeatedly. I wanted to measure when the
last job finished as well as how long each type of job waited.

### Implementation

Changed `Solution::pop` to scan the waiting queue in arrival order and
remove the first job that fits the available worker slots and budget.
Added a regression test that checks whether a 10-unit job can bypass
a 35-unit job while the remaining jobs stay in order.

### Testing and results

- `cargo test first_fit_skips_a_job_that_does_not_fit`: 1 passed, 0 failed.
- `cargo test --all-targets`: 20 passed, 0 failed, 1 ignored. The ignored
  test is the full workload comparison, which I ran separately in release mode.
- In the first paired benchmark, both policies completed the same 1,000 jobs.
  Baseline finished in 38.214 s and First Fit finished in 39.259 s.
  First Fit took 1.045 s longer, for -2.73% time saved.
- Mean wait for Io jobs fell from 8.76 s to 3.08 s. Mean wait for Cpu jobs
  rose from 9.18 s to 12.24 s.

### Conclusion

First Fit passed the correctness checks and got Io jobs started sooner
in this run, but the workload took longer to finish. I’ll repeat the
paired comparison to see whether that pattern holds before deciding
whether to keep First Fit or try limiting how often jobs can be bypassed.

## Cycle 4 — Test First Fit scheduling

### Problem

Ok so the orginal scheduler only checked the oldest waiting job. So if the job needed
a 35 budget units and only hd 30 avaiable, then the schduler waited even what a 10-unit job could run.


### Discourse

So first I tried the First Fit scheduling because choosing the earliest job that fits can
put an idle worker to use while a different more expensive job waits. The con is that
expensive jobs can easily be bypassed multiple times. I wanted to measure when the last 
job finished and how long each type of job waited.

### Implementation

Changed `Solution::pop` to scane the queue thats waiting in arrival order and remove the 
first job that fits the available worker slots and budget. Also added a regresion test that
checks if a 10-unit job can bypass a 35-unit job while the other jobs stay in order.

### Testing and results

- `cargo test first_fit_skips_a_job_that_does_not_fit` — 1 passed, 0 failed.
- `cargo test --all-targets` — 20 passed, 0 failed, 1 ignored. The ignored
  test is the full workload comparison, which I ran separately in release mode.

In Run 1 mean wait for Io jobs fell from 8.76 s to 3.08 s. 
Mean wait for Cpu jobs rose from 9.18 s to 12.24 s.

### Conclusion

The First Fit passed the check and got Io jobs started sooner, but the worklod took
longer to finish.

### Follow-up after two more runs

After running it two more times, First Fit took longer to complete the workload in both runs.
The repeated slowdowns is why the next experiment will limit how many times later jobs
can bypass the oldest waiting job.

