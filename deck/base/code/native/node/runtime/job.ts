// Structured-concurrency runtime for Node: a job is a text-producing computation started eagerly when spawned. This
// shim holds STATE and nothing else. What a state means (a cancelled job's `wait` raises `outage`, a timed-out one
// `timeout`, a `gather` with one failure cancels the rest) is decided in Term, in code/task.tree, so every backend
// raises the same typed exceptions and each backend's shim only has to report these five states:
//
//   running     started, not settled
//   done        settled with a result
//   failed      settled by raising. The raised value is kept whole, so a typed Term exception reaches the waiter as
//               itself rather than as a wrapped error
//   cancelled   cancelled before it settled. Its result, or its raise, is discarded when it arrives
//
// WHAT CANCEL DOES HERE. A job's work runs inside an AsyncLocalStorage that names its job, and every runtime wait
// (clock `delay`, job `settle*`) checks it on entry, on exit, and when `cancel` fires its `stops` callbacks: a
// cancelled wait rejects with `__FateJobCancelled` so `try/finally` (`hook end` and `sole-drop:`) unwinds cleanly
// while `job.spawn` settles the job as `cancelled` with zero unhandled rejections and clears any pending timers.
import { AsyncLocalStorage as JobAsyncLocalStorage } from 'node:async_hooks'

// what this runtime keeps on globalThis across bundled copies of this shim
type JobGlobals = {
  __term_job_current?: JobAsyncLocalStorage<SeedJob>
  __term_job_stop?: () => Promise<void> | undefined
  __term_job_wait?: (ms: number) => Promise<void>
}

const __termJobGlobals = globalThis as JobGlobals

// the job whose work is running, read by a wait as it starts and as it ends
const __termJobCurrent: JobAsyncLocalStorage<SeedJob> =
  (__termJobGlobals.__term_job_current ??=
    new JobAsyncLocalStorage<SeedJob>())

class __FateJobCancelled extends Error {
  constructor() {
    super('job cancelled')
    this.name = '__FateJobCancelled'
  }
}

const __termJobCancel = (): Promise<void> =>
  Promise.reject(new __FateJobCancelled())

// what every runtime wait does as it ends: unwind when the job running it was cancelled
const __termJobStop = (): Promise<void> | undefined =>
  __termJobCurrent.getStore()?.state === 'cancelled'
    ? __termJobCancel()
    : undefined

// the clock's sleep of `ms` milliseconds, registered on the current job so cancel clears its timer and unwinds
const __termJobWait = (ms: number): Promise<void> => {
  const self = __termJobCurrent.getStore()
  if (self === undefined) {
    return new Promise<void>(resolve => { setTimeout(resolve, Math.max(0, ms)) })
  }
  if (self.state === 'cancelled') {
    return __termJobCancel()
  }
  return new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => {
      self.stops.delete(stop)
      resolve()
    }, Math.max(0, ms))
    const stop = (): void => {
      clearTimeout(timer)
      reject(new __FateJobCancelled())
    }
    self.stops.add(stop)
  })
}

__termJobGlobals.__term_job_stop = __termJobStop
__termJobGlobals.__term_job_wait = __termJobWait

type SeedJob = {
  promise: Promise<void>
  state: 'running' | 'done' | 'failed' | 'cancelled'
  // any Term value: the public `handle` form is what types it
  result: unknown
  error: unknown
  // removable waiter callbacks waiting on this job, released by settling OR by cancel
  waiting: Set<() => void>
  // the clearers of the job's pending sleeps and active waits, each run by cancel
  stops: Set<() => void>
}

const __termJobRelease = (self: SeedJob): void => {
  if (self.waiting.size === 0) {
    return
  }

  const waiting = [...self.waiting]

  self.waiting.clear()

  for (let i = 0; i < waiting.length; i++) {
    waiting[i]!()
  }
}

const __termJobSnapshotUnique = (jobs: SeedJob[]): SeedJob[] => {
  const unique: SeedJob[] = []
  const seen = new Set<SeedJob>()

  for (let i = 0; i < jobs.length; i++) {
    const one = jobs[i]!

    if (!seen.has(one)) {
      seen.add(one)
      unique.push(one)
    }
  }

  return unique
}

const __termJobOnParentCancel = (detach: () => void): (() => void) => {
  const caller = __termJobCurrent.getStore()

  if (caller === undefined) {
    return () => {}
  }

  if (caller.state === 'cancelled') {
    detach()

    return () => {}
  }

  caller.stops.add(detach)

  return () => {
    caller.stops.delete(detach)
  }
}

const job = {
  // start `work` immediately. `work` may be a synchronous or async closure (the async-closure lowering makes an async
  // one return a promise); either way it is normalized to a promise, and the promise NEVER rejects: its outcome is
  // recorded on the job, so no job can become an unhandled rejection whoever stops waiting for it
  spawn: (work: () => unknown): SeedJob => {
    const self: SeedJob = {
      promise: Promise.resolve(),
      state: 'running',
      result: undefined,
      error: undefined,
      waiting: new Set(),
      stops: new Set(),
    }

    self.promise = Promise.resolve()
      .then(() => __termJobCurrent.run(self, work))
      .then(
        result => {
          if (self.state === 'running') {
            self.state = 'done'
            self.result = result
          }

          __termJobRelease(self)
        },
        error => {
          if (self.state === 'running') {
            if (error instanceof Error && error.name === '__FateJobCancelled') {
              self.state = 'cancelled'
            } else {
              self.state = 'failed'
              self.error = error
            }
          }

          __termJobRelease(self)
        },
      )

    return self
  },

  // resolve once the job is no longer running: settled, or cancelled
  settle: async (self: SeedJob): Promise<void> => {
    if (self.state === 'running') {
      const caller = __termJobCurrent.getStore()

      if (caller !== undefined && caller.state === 'cancelled') {
        return __termJobCancel()
      }

      await new Promise<void>((resolve, reject) => {
        let over = false
        let detachParent = (): void => {}
        const wake = (): void => {
          if (over) {
            return
          }

          over = true
          self.waiting.delete(wake)
          detachParent()
          resolve()
        }

        detachParent = __termJobOnParentCancel(() => {
          if (over) {
            return
          }

          over = true
          self.waiting.delete(wake)
          reject(new __FateJobCancelled())
        })
        self.waiting.add(wake)
      })
    }

    await __termJobStop()
  },

  // the same, giving up after `ms` milliseconds: true when it stopped running in time
  settleWithin: async (self: SeedJob, ms: number): Promise<boolean> => {
    if (self.state !== 'running') {
      await __termJobStop()
      return true
    }

    const caller = __termJobCurrent.getStore()

    if (caller !== undefined && caller.state === 'cancelled') {
      throw new __FateJobCancelled()
    }

    const settled = await new Promise<boolean>((resolve, reject) => {
      let over = false
      let timer: ReturnType<typeof setTimeout> | undefined = undefined
      let detachParent = (): void => {}
      const detach = (): void => {
        self.waiting.delete(wake)
        if (timer !== undefined) {
          clearTimeout(timer)
          timer = undefined
        }
        detachParent()
      }
      const wake = (): void => {
        if (over) {
          return
        }
        over = true
        detach()
        resolve(true)
      }

      detachParent = __termJobOnParentCancel(() => {
        if (over) {
          return
        }
        over = true
        detach()
        reject(new __FateJobCancelled())
      })
      timer = setTimeout(() => {
        if (over) {
          return
        }
        over = true
        detach()
        resolve(false)
      }, Math.max(0, ms))
      self.waiting.add(wake)
    })

    await __termJobStop()
    return settled
  },

  // resolve once every job has stopped running, or as soon as ONE has failed or been cancelled: what `gather` waits
  // for, so the first failure is seen when it happens rather than after every job before it in the list
  settleGroup: async (jobs: SeedJob[]): Promise<void> => {
    const unique = __termJobSnapshotUnique(jobs)

    if (unique.length === 0) {
      await __termJobStop()
      return
    }

    const pending: SeedJob[] = []

    for (let i = 0; i < unique.length; i++) {
      const one = unique[i]!
      if (one.state === 'failed' || one.state === 'cancelled') {
        await __termJobStop()
        return
      }
      if (one.state === 'running') {
        pending.push(one)
      }
    }

    if (pending.length === 0) {
      await __termJobStop()
      return
    }

    const caller = __termJobCurrent.getStore()

    if (caller !== undefined && caller.state === 'cancelled') {
      return __termJobCancel()
    }

    await new Promise<void>((resolve, reject) => {
      let left = pending.length
      let over = false
      let detachParent = (): void => {}
      const entries: Array<[SeedJob, () => void]> = []
      const detachAll = (): void => {
        for (let i = 0; i < entries.length; i++) {
          const entry = entries[i]!
          entry[0].waiting.delete(entry[1])
        }
        entries.length = 0
        detachParent()
      }
      const finish = (): void => {
        if (over) {
          return
        }
        over = true
        detachAll()
        void Promise.resolve().then(resolve)
      }

      detachParent = __termJobOnParentCancel(() => {
        if (over) {
          return
        }
        over = true
        detachAll()
        reject(new __FateJobCancelled())
      })

      for (let i = 0; i < pending.length; i++) {
        const one = pending[i]!
        const onDone = (): void => {
          if (over) {
            return
          }
          one.waiting.delete(onDone)
          left--
          if (one.state !== 'done' || left === 0) {
            finish()
          }
        }
        entries.push([one, onDone])
        one.waiting.add(onDone)
      }
    })

    await __termJobStop()
  },

  // resolve as soon as ANY job has stopped running, for any reason: what a supervisor waits for, since a permanent
  // child that returns normally must be restarted too, and `settleGroup` waits through a normal return
  settleAny: async (jobs: SeedJob[]): Promise<void> => {
    const unique = __termJobSnapshotUnique(jobs)

    if (
      unique.length === 0 ||
      unique.some(one => one.state !== 'running')
    ) {
      await __termJobStop()
      return
    }

    const caller = __termJobCurrent.getStore()

    if (caller !== undefined && caller.state === 'cancelled') {
      return __termJobCancel()
    }

    await new Promise<void>((resolve, reject) => {
      let over = false
      let detachParent = (): void => {}
      const detachAll = (): void => {
        for (let i = 0; i < unique.length; i++) {
          unique[i]!.waiting.delete(wake)
        }
        detachParent()
      }
      const wake = (): void => {
        if (over) {
          return
        }
        over = true
        detachAll()
        void Promise.resolve().then(resolve)
      }

      detachParent = __termJobOnParentCancel(() => {
        if (over) {
          return
        }
        over = true
        detachAll()
        reject(new __FateJobCancelled())
      })

      for (let i = 0; i < unique.length; i++) {
        unique[i]!.waiting.add(wake)
      }
    })

    await __termJobStop()
  },

  state: (self: SeedJob): string => self.state,

  result: (self: SeedJob): unknown => self.result,

  // raise what the job raised, unchanged
  rethrow: (self: SeedJob): unknown => {
    throw self.error
  },

  cancel: (self: SeedJob): void => {
    if (self.state === 'running') {
      self.state = 'cancelled'

      // its pending sleeps: cleared, so none holds the event loop, and the waits never end
      const stops = [...self.stops]

      self.stops.clear()

      for (const stop of stops) {
        stop()
      }

      __termJobRelease(self)
    }
  },

  alive: (self: SeedJob): boolean => self.state === 'running',
}
