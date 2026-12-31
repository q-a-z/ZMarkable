#pragma once
#include <string.h>
// Stable Library kind numbers shared with ui/library.rs.
enum book_kind { BOOK_PDF=3, BOOK_EPUB, BOOK_FB2, BOOK_FB2_ZIP, BOOK_TXT,
                 BOOK_MOBI, BOOK_HTML, BOOK_CBZ, BOOK_DJVU };
static inline int book_suffix(const char *suffix)
{
 static const char *const names[] = {".pdf",".epub",".fb2",".fb2.zip",".txt",".mobi",".html",".cbz",".djvu",".htm",".djv"};
 for (unsigned i=0;i<sizeof(names)/sizeof(*names);i++) {
  const char *s=suffix,*p=names[i];
  while(*p && (*s==*p || (*s>='A'&&*s<='Z'&&*s+32==*p))){p++;s++;}
  if(!*p&&!*s)return i==9?BOOK_HTML:i==10?BOOK_DJVU:BOOK_PDF+(int)i;
 }
 return 0;
}
static inline int book_member(const char *id,const char *name)
{
 size_t n=strlen(id);
 return strncmp(id,name,n)?0:book_suffix(name+n);
}
