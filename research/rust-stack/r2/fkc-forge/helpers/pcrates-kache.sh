for m in $(fd -H -t f meta.json "$PS/cache/store"); do jaq -r ".crate_name" "$m"; done | sort | tr "\n" " "
