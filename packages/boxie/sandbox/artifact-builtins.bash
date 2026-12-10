for cli in echo false pwd true; do
    if [[ -x "${PATH%%:*}/$cli" ]]; then enable -n "$cli"; fi
done
