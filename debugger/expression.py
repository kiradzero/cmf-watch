"""The C subset that the emulator's gdb scripts use, evaluated as 32-bit unsigned integers.

`machine` supplies register(name), symbol(name) and read(address, size). Comparisons are unsigned.
"""
import re

MASK = 0xFFFFFFFF
SIZES = {"char": 1, "short": 2, "int": 4, "long": 4, "unsigned": 4, "signed": 4}
TOKEN = re.compile(r"\s*(0[xX][0-9a-fA-F]+|\d+|\$?[A-Za-z_]\w*|<<|>>|<=|>=|==|!=|&&|\|\||[-+*/%&|^~!<>()=])")
BINARY = [["||"], ["&&"], ["|"], ["^"], ["&"], ["==", "!="], ["<", ">", "<=", ">="], ["<<", ">>"], ["+", "-"],
          ["*", "/", "%"]]


class ExpressionError(Exception):
    pass


def tokenize(text):
    tokens, at = [], 0
    text = text.rstrip()
    while at < len(text):
        match = TOKEN.match(text, at)
        if not match:
            raise ExpressionError(f"Invalid character in expression: {text[at:]!r}")
        tokens.append(match[1])
        at = match.end()
    return tokens


class Parser:
    def __init__(self, text, machine, variables):
        self.tokens = tokenize(text)
        self.at = 0
        self.machine = machine
        self.variables = variables

    def peek(self, ahead=0):
        at = self.at + ahead
        return self.tokens[at] if at < len(self.tokens) else None

    def take(self, expected=None):
        token = self.peek()
        if token is None or (expected and token != expected):
            raise ExpressionError(f"Expected {expected or 'an operand'}, got {token or 'the end'}")
        self.at += 1
        return token

    def finish(self):
        if self.peek() is not None:
            raise ExpressionError(f"Unexpected {self.peek()!r}")

    def cast(self):
        """Consumes `(type)` or `(type *)`; returns (size, is_pointer), or None if no cast is next."""
        if self.peek() != "(" or self.peek(1) not in SIZES:
            return None
        self.take("(")
        words = []
        while self.peek() in SIZES:
            words.append(self.take())
        pointer = self.peek() == "*"
        if pointer:
            self.take()
        self.take(")")
        return next((SIZES[w] for w in words if w in ("char", "short")), 4), pointer

    def pointee(self):
        """After a `*`: the (address, size) that a typed pointer operand refers to."""
        cast = self.cast()
        if not cast or not cast[1]:
            raise ExpressionError("Dereference needs a typed pointer such as *(unsigned *)")
        return self.unary(), cast[0]

    def unary(self):
        token = self.peek()
        if token == "*":
            self.take()
            return self.machine.read(*self.pointee())
        if token in ("-", "~", "!"):
            self.take()
            value = self.unary()
            return {"-": -value, "~": ~value, "!": int(not value)}[token] & MASK
        cast = self.cast()
        if cast:
            size, pointer = cast
            value = self.unary()
            return value if pointer else value & ((1 << 8 * size) - 1)
        return self.primary()

    def primary(self):
        token = self.take()
        if token == "(":
            value = self.binary()
            self.take(")")
            return value
        if token[0].isdigit():
            return int(token, 0) & MASK
        if token.startswith("$"):
            name = token[1:]
            return self.variables[name] if name in self.variables else self.machine.register(name)
        if token[0].isalpha() or token[0] == "_":
            return self.machine.symbol(token)
        raise ExpressionError(f"Unexpected {token!r}")

    def binary(self, level=0):
        if level == len(BINARY):
            return self.unary()
        left = self.binary(level + 1)
        while self.peek() in BINARY[level]:
            operator = self.take()
            if operator in ("&&", "||"):
                # The skipped side may dereference a pointer that the left side just ruled out.
                if bool(left) == (operator == "||"):
                    self.skip(level + 1)
                    left = int(bool(left))
                else:
                    left = int(bool(self.binary(level + 1)))
            else:
                left = apply(operator, left, self.binary(level + 1))
        return left

    def skip(self, level):
        machine, self.machine = self.machine, Inert()
        try:
            self.binary(level)
        finally:
            self.machine = machine


class Inert:
    def register(self, name):
        return 1

    symbol = register

    def read(self, address, size):
        return 1


def apply(operator, a, b):
    if operator in ("/", "%") and b == 0:
        raise ExpressionError("Division by zero")
    return int({"|": lambda: a | b, "^": lambda: a ^ b, "&": lambda: a & b, "==": lambda: a == b,
                "!=": lambda: a != b, "<": lambda: a < b, ">": lambda: a > b, "<=": lambda: a <= b,
                ">=": lambda: a >= b, "<<": lambda: a << b if b < 32 else 0, ">>": lambda: a >> b,
                "+": lambda: a + b, "-": lambda: a - b, "*": lambda: a * b, "/": lambda: a // b,
                "%": lambda: a % b}[operator]()) & MASK


def evaluate(text, machine, variables):
    parser = Parser(text, machine, variables)
    value = parser.binary()
    parser.finish()
    return value


def assign(text, machine, variables):
    """`$name = expr` or `*(type *)expr = expr`."""
    parser = Parser(text, machine, variables)
    token = parser.take()
    if token == "*":
        address, size = parser.pointee()
        name = None
    elif token.startswith("$"):
        name = token[1:]
    else:
        raise ExpressionError(f"Cannot assign to {token!r}")
    parser.take("=")
    value = parser.binary()
    parser.finish()
    if name is None:
        machine.write(address, (value & ((1 << 8 * size) - 1)).to_bytes(size, "little"))
    elif machine.has_register(name):
        machine.set_register(name, value)
    else:
        variables[name] = value
