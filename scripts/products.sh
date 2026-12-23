# Sourced by build.sh and test.sh from the repository root.
select_products() {
    local choice=${1:-all}
    if (( $# > 1 )); then choice=invalid; fi
    case "${choice:l}" in
        rain) products=(Rain) ;;
        line) products=(Line) ;;
        all) products=(Rain Line) ;;
        -h|--help) echo "用法  $ZSH_ARGZERO [rain|line|all]（默认 all）"; exit 0 ;;
        *) echo "用法  $ZSH_ARGZERO [rain|line|all]（默认 all）" >&2; exit 2 ;;
    esac
}
