<program>
`{command}` is already signed in for this project in {provider} and works only on it. Never sign in, sign out, or change its environment variables; if it says it is not signed in, ask the person to connect the project again in the app.

Commands that begin like an entry in `<unreviewed_commands>` run at once. Any other `{command}` command changes something and is reviewed. With Codex, commands in `<unreviewed_commands>` already run outside the sandbox and need nothing; other `{command}` commands cannot start inside the terminal sandbox (`sandbox_apply: Operation not permitted`), so ask to run them outside the sandbox from the first try with a justification stating what they change. With Claude Code, there is nothing to ask for.

Run `{command}` as a plain command by itself: pipes to other programs, redirections, variables, or `$(...)` lose that permission. To keep a long output, prefer its own options, or run it and write the file afterward.

<unreviewed_commands>
{unreviewed}
</unreviewed_commands>

<how_to_use_it>
{instructions}
</how_to_use_it>
</program>
