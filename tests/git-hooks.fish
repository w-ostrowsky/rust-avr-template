#!/usr/bin/env -S fish --no-config

# Checks the pre-commit hook: every test tries a commit in a new, empty project.
#
# Usage: tests/git-hooks.fish

set -g hooks (path resolve (status dirname)/../scripts/git-hooks)
set -g projects (path resolve (status dirname)/..)/target/git-hooks-test
set -g failed 0

mkdir -p $projects
or exit 1

function new_project
    cd (mktemp -d $projects/XXXXXX)
    or exit 1
    git init --quiet
    git config user.name test
    git config user.email test@example.com
    git config core.hooksPath $hooks
    mkdir src
    printf '[package]\nname = "test"\nedition = "2021"\n' >Cargo.toml
    echo 'pub fn one() {}' >src/lib.rs
    git add .
end

# Usage: expect <accepted|refused> <text in the output> <name of the test>
function expect
    set -l result refused
    set -l output (git commit --message test 2>&1)
    and set result accepted
    if test $result = $argv[1]; and string match --quiet "*$argv[2]*" -- "$output"
        echo "  $argv[3]: ok"
    else
        echo "  $argv[3]: FAILED, $result: $output"
        set failed (math $failed + 1)
    end
end

new_project
expect accepted '' 'clean files'

new_project
printf 'one\ntwo  \n' >notes.txt
git add notes.txt
expect refused 'notes.txt:2: trailing whitespace' 'whitespace at the end of a line'

new_project
printf 'echo one  \n' >'my script.fish'
git add 'my script.fish'
expect refused 'my script.fish:1: trailing whitespace' 'fish script, space in the name'

new_project
seq 30 >old.txt
git add old.txt
git commit --quiet --no-verify --message first
git mv old.txt new.txt
echo 'end  ' >>new.txt
git add new.txt
expect refused 'new.txt:31: trailing whitespace' 'renamed and changed file'

# Only the staged part counts, and the rest must stay out of the commit.
new_project
echo staged >notes.txt
git add notes.txt
echo 'not staged  ' >>notes.txt
expect accepted '' 'partly staged file'
if test "$(git show HEAD:notes.txt)" != staged; or test "$(tail -n 1 notes.txt)" != 'not staged  '
    echo '  partly staged file: FAILED, the hook changed it'
    set failed (math $failed + 1)
end

new_project
echo 'pub fn  one( ) {}' >src/lib.rs
git add src/lib.rs
expect refused 'cargo fmt' 'Rust code that is not formatted'

# In a subfolder, git still starts the hook in the main folder.
new_project
printf 'one  \n' >src/notes.txt
git add src/notes.txt
cd src
expect refused 'src/notes.txt:1: trailing whitespace' 'commit from a subfolder'

echo "  $failed failed"
test $failed -eq 0
