
resource "example_resource" "example" {
  # xenoform: applied resource_transform "from_include"
  name = "example"
    source = ( "include")
}

