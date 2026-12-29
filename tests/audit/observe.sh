#!/usr/bin/env bash
set -euo pipefail
inputs="$GITHUB_WORKSPACE/tests/audit"
cd "$RUNNER_TEMP"
ln -s "$RATTLE_UPSTREAM" rattle

fetch_candidate() {
    local repo=$1 rev=$2 dir=${1#*/}
    git init -q "$dir"
    git -C "$dir" fetch -q --depth 1 "https://github.com/$repo" "$rev"
    git -C "$dir" checkout -q --detach FETCH_HEAD
    [ "$(git -C "$dir" rev-parse HEAD)" = "$rev" ]
    echo "$repo $rev"
}

fetch_candidate "$CANDIDATE" "$REVISION"
name=${CANDIDATE#*/}
if [ "$name" = rattle-secp256k1 ]; then
    fetch_candidate PraxisGrove/rattle-bigint 40e6459091d9905f436bc724dc219017626c4816
    fetch_candidate PraxisGrove/rattle-crypto 43f343a7a72212b9f4bb4036203d954d34d0c170
    fetch_candidate PraxisGrove/rattle-sha3 9d30a37547ea4c94e6274f3258f51d75217e324a
    for module in rattle-{bigint,crypto,sha3,secp256k1}; do
        sed -i 's/proved = False/proved = True/g' "$module/BUILD.bazel"
        [ "$(grep -c 'proved = True' "$module/BUILD.bazel")" -eq 2 ]
    done
    echo "Required proofs for all eight targets in the four modules"
    cd "$name"
    python3 -B "$inputs/schnorr.py"
    options=()
    for dep in bigint crypto sha3; do
        options+=("--override_module=rattle_$dep=$RUNNER_TEMP/rattle-$dep")
    done
    bazel build "${options[@]}" //:rattle_secp256k1
    bazel test "${options[@]}" --test_output=all //audit:bip340
    exit
fi

cd "$name"
if [ "$name" = rattle-strict-der ]; then
    bazel build //:strict_der
    bazel test --test_output=all //:strict_der_test //tests/e2e:strict_der_e2e_test
    exit
fi

crate=${name%-rattle}
case "$crate" in
    bip32|bip39) python3 -B "$inputs/hd.py" "$crate" ;;
    sha2|ripemd) python3 -B "$inputs/hashes.py" "$crate" ;;
    *) cp "$inputs/$crate.cases" . ;;
esac
bazel build "//$crate" //tests/vector_test
run=bazel-bin/tests/vector_test/vector_test
echo "$crate: checking public cases"
timeout 180 "$run" "$PWD/$crate.cases"

if [ "$crate" = ripemd ]; then
    bazel test --test_output=all //ripemd:ripemd_test
fi
if [ "$crate" = bip32 ]; then
    echo "BIP32 vector 5, entries 7-10: strict root metadata rejection"
    timeout 180 "$run" "$PWD/bip32-scope.cases" | sed -E 's/(xprv|xpub)[[:alnum:]]+/<public-vector>/g'
fi
if [ "$crate" = sha2 ] || [ "$crate" = ripemd ]; then
    echo "Negative control: truncate one expected digest by a byte"
    sed '1s/..$//' "$crate.cases" > short.cases
    status=0
    timeout 180 "$run" "$PWD/short.cases" > negative.log || status=$?
    cat negative.log
    [ "$status" = 1 ]
    grep -q ', 1 failed$' negative.log
fi
