resource_transform "existing" {
  resource_type_pattern = "example_*"
  delete_paths          = ["unused"]
}

# xenoform: ignore resource_transform "unknown"
resource "example_resource" "example" {}
