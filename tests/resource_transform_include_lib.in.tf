macro "source_from_include" {
  return = "include"
}

resource_transform "from_include" {
  resource_type_pattern = "example_*"

  merge {
    source = macro::source_from_include()
  }
}
