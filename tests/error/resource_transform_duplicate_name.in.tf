resource_transform "duplicate" {
  resource_type_pattern = "example_*"
  delete_paths          = ["unused"]
}

resource_transform "duplicate" {
  resource_type_pattern = "other_*"
  delete_paths          = ["unused"]
}
