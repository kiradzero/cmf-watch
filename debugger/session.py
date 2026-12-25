"""A Cortex-M guest behind QEMU's gdbstub, driven through the LLDB API."""
import lldb

TRIPLE = "thumbv7em-none-eabi"
REGISTERS = {f"r{i}" for i in range(13)} | {"sp", "lr", "pc", "xpsr"}
CHUNK = 0x10000


class SessionError(Exception):
    pass


def check(error):
    if not error.Success():
        raise SessionError(error.GetCString() or "unknown LLDB error")


class Session:
    def __init__(self, elf=None):
        self.debugger = lldb.SBDebugger.Create(False)
        self.debugger.SetAsync(False)
        error = lldb.SBError()
        self.target = self.debugger.CreateTarget(elf or "", TRIPLE, None, False, error)
        check(error)
        self.process = None

    def connect(self, address):
        host, _, port = address.rpartition(":")
        error = lldb.SBError()
        process = self.target.ConnectRemote(self.debugger.GetListener(), f"connect://{host or '127.0.0.1'}:{port}",
                                            "gdb-remote", error)
        check(error)
        if process.GetState() != lldb.eStateStopped:
            raise SessionError(f"Remote did not stop on connect: {lldb.SBDebugger.StateAsCString(process.GetState())}")
        self.process = process

    def alive(self):
        return self.process is not None and self.process.GetState() == lldb.eStateStopped

    def require_alive(self):
        if not self.alive():
            raise SessionError("The program is not being run.")

    def resume(self):
        """Runs to the next stop. Returns the stop address, or None once the guest is gone."""
        self.require_alive()
        error = self.process.Continue()
        if not self.alive():
            return None
        check(error)
        return self.register("pc")

    def add_breakpoint(self, address):
        breakpoint = self.target.BreakpointCreateByAddress(address & ~1)
        if not breakpoint.IsValid():
            raise SessionError(f"Cannot set a breakpoint at {address:#x}")
        return breakpoint.GetID()

    def remove_breakpoint(self, number):
        self.target.BreakpointDelete(number)

    def has_register(self, name):
        return name in REGISTERS

    def find_register(self, name):
        self.require_alive()
        if name not in REGISTERS:
            raise SessionError(f"Unknown variable or register ${name}")
        # A write to pc or sp invalidates the frame, so it is looked up every time.
        value = self.process.GetSelectedThread().GetFrameAtIndex(0).FindRegister(name)
        if not value.IsValid():
            raise SessionError(f"The remote has no register {name}")
        return value

    def register(self, name):
        error = lldb.SBError()
        value = self.find_register(name).GetValueAsUnsigned(error, 0)
        check(error)
        return value & 0xFFFFFFFF

    def set_register(self, name, value):
        error = lldb.SBError()
        if name == "pc":
            value &= ~1
        self.find_register(name).SetValueFromCString(f"{value:#x}", error)
        check(error)

    def symbol(self, name):
        for context in self.target.FindSymbols(name):
            address = context.GetSymbol().GetStartAddress()
            load = address.GetLoadAddress(self.target)
            return load if load != lldb.LLDB_INVALID_ADDRESS else address.GetFileAddress()
        raise SessionError(f'No symbol "{name}" in current context.')

    def read(self, address, size):
        return int.from_bytes(self.read_bytes(address, size), "little")

    def read_bytes(self, address, size):
        self.require_alive()
        data = bytearray()
        while len(data) < size:
            error = lldb.SBError()
            part = self.process.ReadMemory(address + len(data), min(CHUNK, size - len(data)), error)
            check(error)
            data += part
        return bytes(data)

    def write(self, address, data):
        self.require_alive()
        for at in range(0, len(data), CHUNK):
            part = data[at:at + CHUNK]
            error = lldb.SBError()
            written = self.process.WriteMemory(address + at, part, error)
            check(error)
            if written != len(part):
                raise SessionError(f"Short write at {address + at:#x}: {written} of {len(part)} bytes")

    def monitor(self, command):
        self.require_alive()
        result = lldb.SBCommandReturnObject()
        self.debugger.GetCommandInterpreter().HandleCommand(f"process plugin packet monitor {command}", result)
        if not result.Succeeded():
            raise SessionError(result.GetError().strip())
        return result.GetOutput() or ""

    def detach(self):
        if self.alive():
            check(self.process.Detach())
        self.process = None
