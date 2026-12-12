#!/usr/bin/env bash
# hurl setup - tldr pages/common/hurl.md (tldr-pages be92b292, 6 examples). Placeholders and skips: ../REVIEW.md
APP=hurl; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
prepare_app
start_http
U=http://127.0.0.1:$HTTP_PORT
cat >"$A/requests.hurl" <<EOT
GET $U/
HTTP 200
[Asserts]
body contains "vortex fixture"

GET $U/api/users
HTTP 200
[Asserts]
jsonpath "\$" count == 8
jsonpath "\$[0].name" == "user1"

GET $U/api/users/3
HTTP 200
[Captures]
city: jsonpath "\$.city"
[Asserts]
jsonpath "\$.id" == 3

POST $U/api/echo
Content-Type: application/json
{"city": "{{city}}", "n": 3}
HTTP 200
[Asserts]
jsonpath "\$.length" > 0
jsonpath "\$.body" contains "city"

GET $U/api/redirect
[Options]
location: true
HTTP 200
[Asserts]
jsonpath "\$" count == 8

GET $U/data.json
HTTP 200
[Asserts]
header "Content-Type" contains "json"
jsonpath "\$.cities" count == 12

GET $U/api/users/99
HTTP 404
EOT
printf 'user=vortex\n' >"$A/variables.env"
printf 'token=vortex-secret\n' >"$A/secrets.env"
