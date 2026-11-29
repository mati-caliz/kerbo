#!/bin/bash
echo '$HOME'
echo '${HOME}'
echo '$(date)'
echo 'no `date` here'
echo 'a ` b'
echo '$1 and $_x'
echo \'$HOME\'
sed 's/$/x/'
sed '$d'
sed '$a text'
sed 's/$HOME/x/'
sed '${p}'
find . -exec sh -c 'echo "$1"' _ {} \;
find . -execdir grep '$x' {} \;
find . -name '$x'
git filter-branch --tree-filter 'rm $FILE'
git log --format='$x'
mumps -run %XCMD 'write $H'
mumps -run other 'write $H'
mumps -run
/usr/bin/awk '{print $1}'
gawk '{print $1}'
perl -e 'print $x'
PS1='$PWD> '
OTHER='$PWD'
[ -v '$x' ]
[ -n '$x' ]
trap 'echo $?' EXIT
eval 'echo $x'
ssh host 'echo $HOME'
jq '.a | $x'
x=1 '$cmd'
