for cli in echo false printf pwd test true; do
    if [[ -x "${PATH%%:*}/$cli" ]]; then enable -n "$cli"; fi
done
