# Product selection for build.sh. Source it from the repository root.
# (test.sh has its own targets, including rio and docs, which cannot be packaged here.)
#
# select_products <usage> [arg...]
#   Accepts exactly one product name, `rain` or `line` (case-insensitive), and sets
#   the global array `products` to the matching SwiftPM product. `-h`/`--help`
#   prints <usage> and exits 0; anything else prints <usage> to stderr and exits 2.
select_products() {
    local usage=$1
    shift
    local choice=${1:-}
    (( $# == 1 )) || choice=invalid
    case "${choice:l}" in
        rain) products=(Rain) ;;
        line) products=(Line) ;;
        -h|--help) print -r -- "$usage"; exit 0 ;;
        *) print -r -u2 -- "$usage"; exit 2 ;;
    esac
}
