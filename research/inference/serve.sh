#!/usr/bin/env bash
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."
mkdir -p target/inference
cd target/inference
run=$(mktemp -d "$PWD/run.XXXXXXXX")
export HOME=$run TMPDIR=$run

cleanup() {
    if [[ -n ${server_pid:-} ]]; then
        kill "$server_pid" 2>/dev/null || true
        wait "$server_pid" || true
    fi
    if [[ api-key -ef "$run/key" ]]; then rm api-key; fi
    rm -r "$run"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

openssl rand -hex 32 > "$run/key"
if ! ln "$run/key" api-key; then
    echo "请先停止本地推理服务。若上次异常退出，确认服务已结束后删除 target/inference/api-key。" >&2
    exit 1
fi

fetch() {
    local file=$1 digest=$2 url=$3
    if [[ ! -f $file ]]; then
        curl -q --proto '=https' --fail --location --output "$run/$file" "$url"
        mv "$run/$file" "$file"
    fi
    if ! echo "$digest  $file" | sha256sum --check; then
        echo "校验失败，请删除 target/inference/$file 后重新运行。" >&2
        exit 1
    fi
}

fetch llama.tar.gz 9dfd06783e12d2d03db426fa77497f380acea847b8b3ce1c24b9d6b11b401e9b \
    https://github.com/ggml-org/llama.cpp/releases/download/b13171/llama-b13171-bin-ubuntu-x64.tar.gz
model=7f4030143c1c477224c5434f8272c662a8b042079a0a584f0a27a1684fe2e1fa
fetch qwen3-0.6b.gguf "$model" "https://registry.ollama.ai/v2/library/qwen3/blobs/sha256:$model"
tar -xzf llama.tar.gz -C "$run"

env -i HOME="$HOME" TMPDIR="$TMPDIR" PATH=/usr/bin:/bin \
    "$run/llama-b13171/llama-server" --model qwen3-0.6b.gguf --alias qwen3:0.6b \
    --host 127.0.0.1 --port 0 --api-key-file api-key --cors-origins localhost \
    --offline --threads 2 --threads-batch 2 --gpu-layers 0 --parallel 2 --ctx-size 65536 \
    --no-ui --no-slots --cache-ram 0 --jinja --reasoning off --temp 0 &
server_pid=$!
wait "$server_pid"
unset server_pid
