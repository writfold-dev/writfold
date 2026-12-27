" Colours for Writfold's vocabulary language.
if exists("b:current_syntax")
  finish
endif

" A hyphen joins the parts of a name: `in-use` is one word.
syntax iskeyword @,48-57,_,-,/

syntax keyword writfoldVocabStatement abstract kind extend is relation lifecycle rule
syntax keyword writfoldVocabOperator all some no lone one disj and or not implies iff in
syntax keyword writfoldVocabKeyword via list of acyclic source target per at most starts state final never through reach from after the fact needs gate
syntax keyword writfoldVocabType text int bool null any ref
syntax keyword writfoldVocabBoolean true false

syntax match writfoldVocabName "`[A-Za-z0-9_./-]\+`"
syntax match writfoldVocabNumber "\%(^\|[^A-Za-z0-9_/-]\)\@<=-\=\d\+\ze\%($\|[^A-Za-z0-9_-]\)"
syntax match writfoldVocabKey "[A-Za-z_][A-Za-z0-9_/-]*\ze?\=\s*:"
syntax match writfoldVocabSymbol "->\|\.\.\|<=>\|=>\|!=\|<=\|>=\|=<\|&&\|||\|[|.+&^~=<>!?]"
syntax region writfoldVocabString start=+"+ skip=+\\.+ end=+"+ end=+$+ contains=writfoldVocabEscape
syntax match writfoldVocabEscape +\\\([\\"nt]\|u{\x\+}\)+ contained
syntax match writfoldVocabComment "\(--\|//\).*$"

highlight default link writfoldVocabStatement Statement
highlight default link writfoldVocabOperator Operator
highlight default link writfoldVocabKeyword Keyword
highlight default link writfoldVocabType Type
highlight default link writfoldVocabBoolean Boolean
highlight default link writfoldVocabNumber Number
highlight default link writfoldVocabKey Identifier
highlight default link writfoldVocabSymbol Operator
highlight default link writfoldVocabString String
highlight default link writfoldVocabEscape SpecialChar
highlight default link writfoldVocabComment Comment

let b:current_syntax = "vocab"
