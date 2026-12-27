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

## Vim and Neovim

Copy the two folders of `editors/vim` into your configuration:

```sh
cp -r editors/vim/ftdetect editors/vim/syntax ~/.vim/
```

For Neovim the target is `~/.config/nvim/`. Other editors that read TextMate grammars can
use `vscode/vocab.tmLanguage.json` as it is.

## A Git forge

One line in `.gitattributes` colours `.vocab` files as Alloy, the nearest language a forge
knows. It leaves `kind`, `relation` and `lifecycle` plain.

```text
*.vocab linguist-language=Alloy
```

`writfold kb init --example vocabulary` writes it.

## Chats and the harness

The Writfold harness colours a code block marked `vocab`.
