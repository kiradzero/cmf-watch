"""Runs the gdb command subset found in cmf-watch-utils and cmf-watch-sdk. Anything else is an error."""
import re
import shlex
from pathlib import Path

from debugger.expression import ExpressionError, assign, evaluate

IGNORED_SETTINGS = {"architecture", "confirm", "height", "pagination", "remotetimeout", "width"}
FORMAT = re.compile(r"%(#?)(0?\d*)(?:l{0,2})([duxc%])")


class ScriptError(Exception):
    pass


def parse_block(lines, nested=False):
    """Turns lines into commands and (keyword, condition, body, otherwise) tuples; consumes `lines`."""
    commands = []
    while lines:
        line = lines.pop(0).strip()
        if not line or line.startswith("#"):
            continue
        word, _, rest = line.partition(" ")
        if word in ("end", "else"):
            if not nested:
                raise ScriptError(f"Unexpected {word}")
            return commands, word
        if word in ("if", "while"):
            body, closer = parse_block(lines, True)
            otherwise = []
            if closer == "else":
                otherwise, closer = parse_block(lines, True)
            if closer != "end":
                raise ScriptError(f"Bad {word} block")
            commands.append((word, rest, body, otherwise))
        else:
            commands.append(line)
    if nested:
        raise ScriptError("Missing end")
    return commands, None


def split_arguments(text):
    """The quoted format string and its comma separated expressions."""
    match = re.match(r'\s*"((?:[^"\\]|\\.)*)"\s*(?:,(.*))?$', text, re.S)
    if not match:
        raise ScriptError("Bad format string")
    arguments, depth, start = [], 0, 0
    rest = match[2] or ""
    for at, char in enumerate(rest):
        depth += (char == "(") - (char == ")")
        if char == "," and not depth:
            arguments.append(rest[start:at])
            start = at + 1
    if rest.strip():
        arguments.append(rest[start:])
    return match[1].encode().decode("unicode_escape"), arguments


def render(template, values):
    values = iter(values)

    def one(match):
        alternate, width, kind = match.groups()
        if kind == "%":
            return "%"
        try:
            value = next(values)
        except StopIteration:
            raise ScriptError("Bad format string, missing arguments") from None
        if kind == "c":
            return chr(value & 0xFF)
        if kind == "d" and value & 0x80000000:
            value -= 1 << 32
        return format(value, f"{alternate if kind == 'x' else ''}{width}{'x' if kind == 'x' else 'd'}")

    text = FORMAT.sub(one, template)
    if next(values, None) is not None:
        raise ScriptError("Bad format string, too many arguments")
    return text


class Interpreter:
    def __init__(self, session, emit):
        self.session = session
        self.emit = emit
        self.variables = {}
        self.breakpoints = {}

    def value(self, text):
        return evaluate(text, self.session, self.variables)

    def run(self, commands):
        for command in commands:
            if isinstance(command, str):
                self.execute(command)
                continue
            word, condition, body, otherwise = command
            if word == "if":
                self.run(body if self.value(condition) else otherwise)
            else:
                while self.value(condition):
                    self.run(body)

    def execute(self, line):
        word, _, rest = line.partition(" ")
        handler = getattr(self, f"do_{word}", None)
        if not handler:
            raise ScriptError(f'Undefined command: "{word}". The LLDB-backed gdb subset does not implement it.')
        handler(rest.strip())

    def do_target(self, rest):
        kind, _, address = rest.partition(" ")
        if kind != "remote":
            raise ScriptError(f"Unsupported target {kind}")
        self.session.connect(address.strip())
        self.emit(f"Remote debugging using {address.strip()}\n")

    def do_set(self, rest):
        if rest.split(" ")[0] in IGNORED_SETTINGS:
            return
        assign(rest.removeprefix("var "), self.session, self.variables)

    def do_break(self, rest, temporary=False):
        location, _, condition = rest.partition(" if ")
        location = location.strip()
        address = self.value(location[1:] if location.startswith("*") else location) & ~1
        number = self.session.add_breakpoint(address)
        self.breakpoints[number] = (address, condition.strip(), temporary)
        self.emit(f"{'Temporary breakpoint' if temporary else 'Breakpoint'} {number} at {address:#x}\n")

    def do_tbreak(self, rest):
        self.do_break(rest, temporary=True)

    def do_continue(self, _):
        while True:
            pc = self.session.resume()
            if pc is None:
                self.emit("[Inferior 1 (Remote target) exited normally]\n")
                return
            here = [(n, b) for n, b in self.breakpoints.items() if b[0] == pc]
            hits = [(n, b) for n, b in here if not b[1] or self.value(b[1])]
            if here and not hits:
                continue
            for number, (_, _, temporary) in hits:
                if temporary:
                    self.session.remove_breakpoint(number)
                    del self.breakpoints[number]
            self.emit(f"{'Breakpoint' if hits else 'Stopped'}, {pc:#010x}\n")
            return

    def do_printf(self, rest):
        template, arguments = split_arguments(rest)
        self.emit(render(template, [self.value(a) for a in arguments]))

    def do_restore(self, rest):
        name, kind, address = (shlex.split(rest) + ["", ""])[:3]
        if kind != "binary":
            raise ScriptError("Only `restore FILE binary ADDRESS` is supported")
        self.session.write(self.value(address), Path(name).read_bytes())

    def do_dump(self, rest):
        words = shlex.split(rest)
        if len(words) != 5 or words[:2] != ["binary", "memory"]:
            raise ScriptError("Only `dump binary memory FILE START STOP` is supported")
        start, stop = self.value(words[3]), self.value(words[4])
        Path(words[2]).write_bytes(self.session.read_bytes(start, stop - start))

    def do_monitor(self, rest):
        self.emit(self.session.monitor(rest))

    def do_detach(self, _):
        self.session.require_alive()
        self.session.detach()

    do_disconnect = do_detach
