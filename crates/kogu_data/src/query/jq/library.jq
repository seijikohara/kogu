# The filters of jq that the library jaq does not have, or that have another result there.

def toarray: if isarray then . else [.] end;
def trimstr($text): ltrimstr($text) | rtrimstr($text);

# The last path comes first, so the position of the other values stays the same.
def delpaths($paths): reduce ($paths | sort | reverse | .[]) as $path (.; getpath($path) |= empty);
def del(f): delpaths([path(f)]);

def csv_value:
    if . == null then ""
  elif isboolean or isnumber then tostring
  elif isstring then "\"" + (split("\"") | join("\"\"")) + "\""
  else error("a row of CSV cannot contain a list or an object") end;
def @csv: if isarray then map(csv_value) | join(",") else error("@csv needs a list") end;

def replace($from; $to): split($from) | join($to);
def tsv_value:
    if . == null then ""
  elif isboolean or isnumber then tostring
  elif isstring then
    replace("\\"; "\\\\") | replace("\t"; "\\t") | replace("\n"; "\\n") | replace("\r"; "\\r")
  else error("a row of TSV cannot contain a list or an object") end;
def @tsv: if isarray then map(tsv_value) | join("\t") else error("@tsv needs a list") end;
