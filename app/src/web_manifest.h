#pragma once
// parse_index requires strict name order. Sort before hashing, not only
// before serialization, because the tree digest is order-sensitive too.
static void web_sort_parts(struct entry parts[3])
{
 for(int i=1;i<3;i++){
  struct entry part=parts[i];
  int j=i;
  while(j>0 && strcmp(parts[j-1].name,part.name)>0){
   parts[j]=parts[j-1];
   --j;
  }
  parts[j]=part;
 }
}
