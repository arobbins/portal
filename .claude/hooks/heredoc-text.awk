function trim(s) {
  sub(/^[[:space:]]+/, "", s)
  sub(/[[:space:]]+$/, "", s)
  return s
}

function takes_text(s) {
  s = trim(s)
  return s ~ /^git([[:space:]]+-C[[:space:]]+[^[:space:]]+)?[[:space:]]+commit([[:space:]]|$)/ ||
    s ~ /^gh[[:space:]]+(pr|issue|api|release)([[:space:]]|$)/ ||
    s ~ /^python3[[:space:]]+scripts\/[[:alnum:]_-]+\.py([[:space:]]|$)/
}

function starts_message(s) {
  s = trim(s)
  return s ~ /^git([[:space:]]+-C[[:space:]]+[^[:space:]]+)?[[:space:]]+commit([[:space:]]+[^[:space:]]+)*[[:space:]]+(-m|--message=?)[[:space:]]*"?$/
}

function takes(e) {
  if (level == 0) return takes_text(seg[0])
  if (level == 1 && kind[1] == "$(" && trim(seg[1]) == "cat" && starts_message(outer[1])) {
    cat[e] = 1
    return 1
  }
  return 0
}

function settle(L,    e) {
  for (e = 1; e <= n; e++) {
    if (!open[e] || at[e] != L || !cat[e] || checked[e]) continue
    if (trim(seg[L]) !~ /^cat[[:space:]]*<<-?[[:space:]]*('[^']*'|"[^"]*"|\\[^[:space:]]+)$/) runs[e] = 1
    checked[e] = 1
  }
}

function writes_file(s) {
  gsub(/[0-9]*>&[0-9-]/, "", s)
  gsub(/[0-9]*>[[:space:]]*\/dev\/null/, "", s)
  return s ~ />/
}

function separator(L,    e) {
  settle(L)
  for (e = 1; e <= n; e++) if (open[e] && at[e] == L && writes_file(seg[L])) runs[e] = 1
  if (L == 0) for (e = 1; e <= n; e++) if (at[e] == 0) open[e] = 0
  seg[L] = ""
}

function pipe(L,    e) {
  for (e = 1; e <= n; e++) if (open[e] && at[e] >= L) runs[e] = 1
  separator(L)
}

function push(what) {
  level++
  kind[level] = what
  outer[level] = seg[level - 1]
  saved[level] = quote
  seg[level - 1] = seg[level - 1] what
  seg[level] = ""
  ar[level] = 0
  pa[level] = 0
  if (what == "${") braces++
  quote = ""
}

function pop(    e) {
  settle(level)
  for (e = 1; e <= n; e++) if (open[e] && at[e] == level) at[e] = level - 1
  quote = saved[level]
  if (kind[level] == "${") braces--
  level--
  seg[level] = seg[level] (kind[level + 1] == "${" ? "}" : ")")
}

function delimiter_at(line, j, len,    c, k, part, word) {
  word = ""
  quoted = 0
  while (j <= len) {
    c = substr(line, j, 1)
    if (c == "'" || c == "\"") {
      k = index(substr(line, j + 1), c)
      if (!k) return ""
      part = substr(line, j + 1, k - 1)
      if (c == "\"" && part ~ /[$`\\]/) return ""
      word = word part
      quoted = 1
      j += k + 1
    } else if (c == "\\") {
      if (j == len) return ""
      word = word substr(line, j + 1, 1)
      quoted = 1
      j += 2
    } else if (c == "$" || c == "`") {
      return ""
    } else if (c ~ /[[:space:];&|<>()]/) {
      break
    } else {
      word = word c
      j++
    }
  }
  dend = j
  return word
}

function heredoc(line, i, len,    j, strip, word) {
  j = i + 2
  strip = 0
  if (substr(line, j, 1) == "-") {
    strip = 1
    j++
  }
  while (j <= len && substr(line, j, 1) ~ /[ \t]/) j++
  word = delimiter_at(line, j, len)
  if (word == "") {
    unsure = 1
    return len + 1
  }
  if (braces > 0) {
    unsure = 1
    return len + 1
  }
  n++
  words[n] = word
  tabs[n] = strip
  at[n] = level
  born[n] = level
  open[n] = 1
  text[n] = quoted && takes(n)
  seg[level] = seg[level] substr(line, i, dend - i)
  return dend
}

function terminator(from, word, strip,    m, line) {
  for (m = from; m <= NR; m++) {
    line = lines[m]
    if (strip) sub(/^\t+/, "", line)
    if (line == word) return m
  }
  return 0
}

function scan(line,    len, i, c, two) {
  len = length(line)
  i = 1
  while (i <= len && !unsure) {
    c = substr(line, i, 1)
    two = substr(line, i, 2)
    if (quote == "'") {
      seg[level] = seg[level] c
      if (c == "'") quote = ""
      i++
    } else if (c == "\\") {
      if (i == len) cont = 1
      seg[level] = seg[level] two
      i += 2
    } else if (quote == "$'") {
      seg[level] = seg[level] c
      if (c == "'") quote = ""
      i++
    } else if (c == "`") {
      unsure = 1
    } else if (two == "$(" && substr(line, i, 3) != "$((") {
      push("$(")
      i += 2
    } else if (quote == "\"") {
      seg[level] = seg[level] c
      if (c == "\"") quote = ""
      i++
    } else if (ar[level] > 0) {
      if (c == "(") pa[level]++
      else if (c == ")" && pa[level] > 0) pa[level]--
      else if (two == "))") {
        ar[level]--
        seg[level] = seg[level] c
        i++
      }
      seg[level] = seg[level] c
      i++
    } else if (substr(line, i, 3) == "$((") {
      ar[level]++
      seg[level] = seg[level] "$(("
      i += 3
    } else if (two == "((") {
      ar[level]++
      seg[level] = seg[level] two
      i += 2
    } else if (two == "$[" || (substr(line, i, 4) == "case" && (i == 1 || substr(line, i - 1, 1) ~ /[[:space:];&|(]/) && substr(line, i + 4, 1) ~ /^[[:space:]]?$/)) {
      unsure = 1
    } else if (two == "${") {
      push("${")
      i += 2
    } else if (c == "}" && kind[level] == "${") {
      pop()
      i++
    } else if (two == "$'") {
      quote = two
      seg[level] = seg[level] two
      i += 2
    } else if (c == "'" || c == "\"") {
      quote = c
      seg[level] = seg[level] c
      i++
    } else if (c == "#" && (i == 1 || substr(line, i - 1, 1) ~ /[[:space:];&|(]/)) {
      return
    } else if (two == "<(" || two == ">(") {
      seg[level] = seg[level] c
      push("(")
      i += 2
    } else if (c == "(") {
      push("(")
      i++
    } else if (c == ")" && kind[level] != "${") {
      if (level > 0) pop()
      else separator(0)
      i++
    } else if (substr(line, i, 3) == "<<<") {
      seg[level] = seg[level] "<<<"
      i += 3
    } else if (two == "<<") {
      i = heredoc(line, i, len)
    } else if (two == "||" || two == "&&" || two == ";;") {
      separator(level)
      i += 2
    } else if (c == "|") {
      pipe(level)
      i++
    } else if (c == "&" && !((i > 1 && substr(line, i - 1, 1) ~ /[<>]/) || substr(line, i + 1, 1) == ">")) {
      separator(level)
      i++
    } else if (c == ";") {
      separator(level)
      i++
    } else {
      seg[level] = seg[level] c
      i++
    }
  }
}

BEGIN {
  level = 0
  n = 0
  braces = 0
}

{ lines[NR] = $0 }

END {
  r = 1
  while (r <= NR && !unsure) {
    first = n + 1
    cont = 0
    scan(lines[r])
    r++
    if (unsure) break
    if (cont || quote != "") {
      if (n >= first) unsure = 1
      seg[level] = seg[level] (cont ? " " : "\n")
      continue
    }
    for (e = first; e <= n; e++) if (born[e] != level || ar[level] > 0) unsure = 1
    separator(level)
    for (e = first; e <= n && !unsure; e++) {
      t = terminator(r, words[e], tabs[e])
      if (!t) unsure = 1
      from[e] = r
      to[e] = t
      r = t + 1
    }
  }
  if (!unsure) {
    for (e = 1; e <= n; e++) {
      if (text[e] && !runs[e]) for (m = from[e]; m <= to[e]; m++) drop[m] = 1
    }
  }
  for (m = 1; m <= NR; m++) if (!drop[m]) print lines[m]
}
