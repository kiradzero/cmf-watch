import unittest

from debugger.expression import ExpressionError, evaluate
from debugger.script import Interpreter, ScriptError, parse_block


class Guest:
    """Memory and registers without a debugger; `stops` are the pc values that resume() returns."""

    def __init__(self, stops=()):
        self.memory = {}
        self.registers = {"r0": 0, "sp": 0x20001005, "pc": 0}
        self.stops = list(stops)
        self.removed = []

    def has_register(self, name):
        return name in self.registers

    def register(self, name):
        return self.registers[name]

    def set_register(self, name, value):
        self.registers[name] = value

    def symbol(self, name):
        return {"provision": 0x20000000}[name]

    def write(self, address, data):
        self.memory.update((address + i, b) for i, b in enumerate(data))

    def read(self, address, size):
        return sum(self.memory[address + i] << 8 * i for i in range(size))

    def add_breakpoint(self, address):
        return 1

    def remove_breakpoint(self, number):
        self.removed.append(number)

    def resume(self):
        return self.stops.pop(0) if self.stops else None


def run(guest, *commands):
    out = []
    Interpreter(guest, out.append).run(parse_block("\n".join(commands).splitlines())[0])
    return "".join(out)


class ScriptTest(unittest.TestCase):
    def test_stack_alignment(self):
        guest = Guest()
        run(guest, "set $sp = ((unsigned) $sp - 256) & ~7")
        self.assertEqual(guest.registers["sp"], 0x20000F00)

    def test_precedence_and_wrap(self):
        self.assertEqual(evaluate("1 + 2 * 3 == 7 && 0xffffffff + 1 == 0", Guest(), {}), 1)

    def test_and_skips_dead_dereference(self):
        self.assertEqual(evaluate("0 && *(unsigned *)0x10", Guest(), {}), 0)
        with self.assertRaises(KeyError):
            evaluate("1 && *(unsigned *)0x10", Guest(), {})

    def test_typed_store(self):
        guest = Guest()
        run(guest, "set *(unsigned *)0x100 = 0x11223344", "set *(unsigned short *)0x100 = 0xe7fe")
        self.assertEqual(guest.read(0x100, 4), 0x1122E7FE)

    def test_free_list_walk(self):
        guest = Guest()
        for address, following, size in ((0x100, 0x200, 24), (0x200, 0, 96)):
            guest.write(address, following.to_bytes(4, "little") + size.to_bytes(4, "little"))
        out = run(guest, "set $p = 0x100", "set $max = 0", "set $n = 0",
                  "while $p != 0 && $n < 4096\n set $s = *(unsigned *)($p + 4) & 0xffffff\n if $s > $max\n"
                  "  set $max = $s\n end\n set $p = *(unsigned *)$p\n set $n = $n + 1\n end",
                  'printf "heap %u %u\\n", $max, $n')
        self.assertEqual(out, "heap 96 2\n")

    def test_conditional_temporary_breakpoint(self):
        guest = Guest([0x40, 0x40])
        guest.write(0x500, bytes(4))
        resume = guest.resume

        def second_time_matches():
            if len(guest.stops) == 1:
                guest.write(0x500, b"\x07\0\0\0")
            return resume()

        guest.resume = second_time_matches
        run(guest, "tbreak *0x41 if *(unsigned *)0x500 == 7", "continue")
        self.assertEqual((guest.stops, guest.removed), ([], [1]))

    def test_exit_message(self):
        self.assertIn("exited normally", run(Guest(), "continue"))

    def test_signed_format(self):
        self.assertEqual(run(Guest(), 'printf "%d %u %#x", 0xffffffff, 5, 255'), "-1 5 0xff")

    def test_unknown_command_fails(self):
        with self.assertRaises(ScriptError):
            run(Guest(), "stepi")
        with self.assertRaises(ExpressionError):
            run(Guest(), "set $r0 = 1 ? 2 : 3")


if __name__ == "__main__":
    unittest.main()
