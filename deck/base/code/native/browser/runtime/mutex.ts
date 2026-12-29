// Minimal one-shot async gate shim for browser channel and mutex suspension.
type AsyncGate = { promise: Promise<void>; wake: () => void; woken: boolean }

const mutex = {
  makeGate: (): AsyncGate => {
    let wake = (): void => {}
    const promise = new Promise<void>(resolve => { wake = resolve })
    return { promise, wake, woken: false }
  },
  waitGate: (gate: AsyncGate): Promise<void> => gate.promise,
  wakeGate: (gate: AsyncGate): boolean => {
    if (gate.woken) return false
    gate.woken = true
    gate.wake()
    return true
  },
}
