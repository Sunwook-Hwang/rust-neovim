"""macOS per-process resource usage read from the harness side (proc_pid_rusage).

ri_phys_footprint is what Activity Monitor shows as "Memory"; RSS on macOS counts
shared/compressed pages differently and is misleading for comparisons.
ri_instructions / ri_cycles are retired-instruction / cycle counters of the
process; they are nearly immune to other load on the machine.
"""
import ctypes
import sys
import threading
import time

RUSAGE_INFO_V4 = 4
_U64 = ctypes.c_uint64


class RusageInfoV4(ctypes.Structure):
    _fields_ = [("ri_uuid", ctypes.c_uint8 * 16)] + [(name, _U64) for name in (
        "ri_user_time", "ri_system_time", "ri_pkg_idle_wkups", "ri_interrupt_wkups",
        "ri_pageins", "ri_wired_size", "ri_resident_size", "ri_phys_footprint",
        "ri_proc_start_abstime", "ri_proc_exit_abstime",
        "ri_child_user_time", "ri_child_system_time", "ri_child_pkg_idle_wkups",
        "ri_child_interrupt_wkups", "ri_child_pageins", "ri_child_elapsed_abstime",
        "ri_diskio_bytesread", "ri_diskio_byteswritten",
        "ri_cpu_time_qos_default", "ri_cpu_time_qos_maintenance", "ri_cpu_time_qos_background",
        "ri_cpu_time_qos_utility", "ri_cpu_time_qos_legacy", "ri_cpu_time_qos_user_initiated",
        "ri_cpu_time_qos_user_interactive", "ri_billed_system_time", "ri_serviced_system_time",
        "ri_logical_writes", "ri_lifetime_max_phys_footprint", "ri_instructions", "ri_cycles",
        "ri_billed_energy", "ri_serviced_energy", "ri_interval_max_phys_footprint",
        "ri_runnable_time")]


class _Timebase(ctypes.Structure):
    _fields_ = [("numer", ctypes.c_uint32), ("denom", ctypes.c_uint32)]


if sys.platform == "darwin":  # importable elsewhere so the self-test can check the summary maths
    _libc = ctypes.CDLL("/usr/lib/libSystem.B.dylib", use_errno=True)
    _libc.proc_pid_rusage.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_void_p]
    _tb = _Timebase()
    _libc.mach_timebase_info(ctypes.byref(_tb))
    TICK_NS = _tb.numer / _tb.denom  # ri_*_time are mach absolute ticks (41.67 ns on Apple Silicon)


def read(pid):
    """Snapshot of the counters the suite uses (bytes, ns, counts)."""
    info = RusageInfoV4()
    if _libc.proc_pid_rusage(pid, RUSAGE_INFO_V4, ctypes.byref(info)) != 0:
        raise OSError(ctypes.get_errno(), f"proc_pid_rusage({pid}) failed")
    return {
        "footprint": info.ri_phys_footprint,
        "lifetime_max_footprint": info.ri_lifetime_max_phys_footprint,
        "resident": info.ri_resident_size,
        "instructions": info.ri_instructions,
        "cycles": info.ri_cycles,
        "user_ns": int(info.ri_user_time * TICK_NS),
        "system_ns": int(info.ri_system_time * TICK_NS),
    }


def delta(before, after):
    """Counter deltas between two snapshots (instructions, cycles, cpu time)."""
    return {k: after[k] - before[k] for k in ("instructions", "cycles", "user_ns", "system_ns")}


class Sampler(threading.Thread):
    """Footprint timeline: (ms since start, bytes) every interval_s, read from outside the editor."""

    def __init__(self, pid, t0_ns, interval_s=0.05):
        super().__init__(daemon=True)
        self.pid, self.t0_ns, self.interval_s = pid, t0_ns, interval_s
        self.points = []
        self._halt = threading.Event()

    def run(self):
        while not self._halt.is_set():
            try:
                fp = read(self.pid)["footprint"]
            except OSError:
                return  # process exited
            self.points.append(((time.perf_counter_ns() - self.t0_ns) / 1e6, fp))
            self._halt.wait(self.interval_s)

    def now_ms(self):
        return (time.perf_counter_ns() - self.t0_ns) / 1e6

    def peak(self, start_ms, end_ms):
        inside = [fp for t, fp in self.points if start_ms <= t <= end_ms]
        return max(inside) if inside else None

    def stop(self):
        self._halt.set()
        self.join()
