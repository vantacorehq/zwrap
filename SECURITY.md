# Security

This crate does not open a socket. It only reads the buffer it is given.

The default decoder refuses more than 32 MiB of output. Raising that limit on untrusted input is a memory bomb; a short block can expand up to the cap. The command line uses the same cap for stdin and for output.

There is no preset dictionary and no zip container. Do not treat a green test as a review of every malformed stream.

There is no secret in the tree. Report a defect as a GitHub issue, or as a private advisory if you think it should not be public.
