##! Command-line options for Forge's scripts, with argparse's exit statuses.

## Arguments split into the values of one variadic flag and everything else.
export type Variadic = {present: Bool, values: List[Str], rest: List[Str]}

## Parses `argv` against a `cli.parse` schema. Help exits 0, misuse exits 2.
export proc parse(argv: List[Str], schema: Record, command: Str) -> Result[Record, Error] {
  if "--help" in argv or "-h" in argv {
    print (cli.usage(schema, command: command))
    exit 0
  }
  match cli.parse(argv, schema, command: command) {
    Ok(options) => options
    Err(error) => {
      eprint $error.message
      exit 2
    }
  }
}

## Takes `flag VALUE...` out of `argv`: every argument up to the next option belongs to it.
export pure take_variadic(argv: List[Str], flag: Str) -> Variadic {
  var present = false
  var taking = false
  var values: List[Str] = []
  var rest: List[Str] = []
  for argument in argv {
    if argument == flag {
      present = true
      taking = true
      values = []
    } else if argument.starts_with(f"{flag}=") {
      present = true
      taking = false
      values = [argument.byte_slice(flag.byte_len() + 1)]
    } else if taking and !argument.starts_with("-") {
      values += [argument]
    } else {
      taking = false
      rest += [argument]
    }
  }
  Variadic(present: present, values: values, rest: rest)
}
