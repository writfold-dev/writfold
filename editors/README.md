# Editor support

Colours for the [vocabulary language](../docs/guide/vocabulary-language.md), in files
named `.vocab`.

## VS Code

Copy the folder `editors/vscode` into your extensions folder and restart VS Code:

```sh
cp -r editors/vscode ~/.vscode/extensions/writfold-vocab
```

On Windows the folder is `%USERPROFILE%\.vscode\extensions`. In a remote window (SSH,
WSL, a container) it is `~/.vscode-server/extensions` on the remote side. To remove it,
delete the copy.

## Something to look at

```sh
writfold kb vocab fmt --stdout > model.vocab
```

This is a printed view of your vocabulary. Writfold does not read `.vocab` files yet:
your vocabulary is still the TOML under `.writfold/vocabulary/`, so editing `model.vocab`
changes nothing.

## Other editors

Editors that read TextMate grammars can use `vscode/vocab.tmLanguage.json` as it is. Vim
and Neovim do not read them, and there is no syntax file for them yet.
