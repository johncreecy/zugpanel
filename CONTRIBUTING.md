# Contributing

Bug reports, ideas and changes are welcome. Questions and ideas go in [Discussions](https://github.com/johncreecy/zugpanel/discussions), bugs in [Issues](https://github.com/johncreecy/zugpanel/issues). For a larger change, open one of those first, so the idea can be agreed on before you spend time on the code.

## AI tools

Using AI tools to write a change is fine, the maintainer does the same, see [How it is built](README.md#how-it-is-built). The same principles apply to every change, whoever or whatever wrote it:

- A human drives the design, and knows why the change is made and what it does.
- A human has read and refined every line, and can explain it.
- It has been validated: the checks below pass, and a change to what the panel draws, reads or does has been tried on a real Pi or in the Mac window.
- It is small and focused, and written like the code around it.

A change that was generated and sent without being read, run and tested may be closed without a review.

## Before you send a change

`dev/scripts/build.sh test` runs what CI runs: fmt, clippy, the tests, the docs and the dependency check. It only needs Docker.

- A new behavior comes with a test. Tests go in `crates/<crate>/tests/`, and in a `tests` module of the file when they need something private.
- Keep real hostnames, IP addresses, entity IDs and secrets out of the change. Examples and tests use made-up names like `light.example` and `homeassistant.example.lan`.
- A setting that is new or changed is explained in `config/example.yaml`, and in the README when a user needs to know.

## License

zugpanel is licensed under the [Apache License 2.0](LICENSE). A change you send is licensed under it too.
