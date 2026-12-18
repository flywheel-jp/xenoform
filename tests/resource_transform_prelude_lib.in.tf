resource_transform "from_prelude" {
  resource_type_pattern = "example_*"

  merge {
    source = "prelude"
  }
}
