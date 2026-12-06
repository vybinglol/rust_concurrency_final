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
