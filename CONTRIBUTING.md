# Contributing

Thanks for wanting to help! Please read this before you put work in.

## Bugs, ideas and questions

If something is broken, open a [bug report](https://github.com/Gur0v/Dreadfront/issues/new?template=bug.yml). If you
have an idea, or something feels unfair, use the [idea
form](https://github.com/Gur0v/Dreadfront/issues/new?template=idea.yml). Questions, stories from your matches and
anything else go in [Discussions](https://github.com/Gur0v/Dreadfront/discussions).

Please report security problems [in private](SECURITY.md).

## What to send

For a small fix, just open a pull request. That goes for bugs, typos, docs and slow spots.

For anything bigger, ask in an issue first and wait for a yes:

- new features
- changes to the rules, the balance or the AI
- changes to how the game looks
- new dependencies

I don't want to turn down something you've already finished.

## Making a change

1. Get the game running with the steps in the [README](README.md#play). [Development](docs/development.md) covers the
   tools, and [Architecture](docs/architecture.md) explains how the code is laid out.
2. Stick to one thing per pull request.
3. If you change how something behaves, add a test. For a bug fix, it should fail without your fix.
4. Run `./check.sh`. GitHub runs the same checks on your pull request.
5. Write commit messages as [Conventional Commits](https://www.conventionalcommits.org), such as `fix: keep boats off
   lakes`.

If you touched the AI or the balance, include [arena](docs/development.md#measuring-the-simulation) results from before
and after. If you changed how something looks, include a picture.

## Code written with AI

You can use AI, as long as you say so in the pull request, understand every line and tested it yourself. If you haven't
read it, I'll close it.

## Rights to your work

You keep the copyright to what you send. By opening a pull request, you confirm that you're allowed to share it, and you
agree that:

- it's under the same licenses as the rest of the repo: [PolyForm Noncommercial](LICENSE.md) for code, and [CC
  BY-NC-SA](assets/LICENSE.txt) for everything in `assets/`
- I, the maintainer, may also publish it as part of Dreadfront anywhere the game is free, including stores like Steam

I'd need your permission for anything beyond that, such as a paid version.

By taking part, you also agree to the [code of conduct](CODE_OF_CONDUCT.md).
