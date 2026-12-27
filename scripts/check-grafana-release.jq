# Compare a pinned image to stable releases on the same major line.
def version:
  capture("^v?(?<major>[0-9]+)\\.(?<minor>[0-9]+)\\.(?<patch>[0-9]+)(?:\\+security-(?<security>[0-9]+))?$")
  | [.major, .minor, .patch, (.security // "0")] | map(tonumber);

($pin | version) as $current
| [ .[] | select(.draft == false and .prerelease == false)
    | {tag: .tag_name, parsed: (.tag_name | version)}
    | select(.parsed[0] == $current[0]) ]
| max_by(.parsed)
| if . == null then "::warning::No stable Grafana \($current[0]) release in the latest page. Check the pin manually."
  elif .parsed > $current then "::warning::Grafana \(.tag) is newer than \($pin). Review compatibility before updating the pin."
  else "Grafana \($pin) is current for the releases checked."
  end
