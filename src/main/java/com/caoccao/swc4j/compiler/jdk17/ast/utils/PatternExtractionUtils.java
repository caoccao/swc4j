/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import com.caoccao.swc4j.ast.enums.Swc4jAstVarDeclKind;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstObjectPatProp;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstTsType;
import com.caoccao.swc4j.ast.pat.*;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeAnn;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeRef;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;
import java.util.Optional;

/**
 * Takes values apart by destructuring patterns: in variable declarations, assignments, loops and
 * parameters.
 */
public final class PatternExtractionUtils {
    private PatternExtractionUtils() {
    }

    private static void convertToElementType(
            ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, ISwc4jAstPat pat, String elementType)
            throws Swc4jByteCodeCompilerException {
        ValueConversionUtils.convert(compiler, code, classWriter, pat, ConstantJavaType.LJAVA_LANG_OBJECT, elementType);
    }

    /**
     * Extract the element type of a pattern from its type annotation.
     */
    private static String extractElementType(
            ByteCodeCompiler compiler, Optional<Swc4jAstTsTypeAnn> typeAnn, boolean isArray, String defaultType)
            throws Swc4jByteCodeCompilerException {
        if (typeAnn.isEmpty()) {
            return defaultType;
        }
        ISwc4jAstTsType tsType = typeAnn.get().getTypeAnn();
        if (tsType instanceof Swc4jAstTsTypeRef typeRef && typeRef.getTypeParams().isPresent()) {
            var params = typeRef.getTypeParams().get().getParams();
            if (!params.isEmpty()) {
                // For List<T>, take first param. For Map<K,V>, take second param (value type)
                try {
                    return compiler.getTypeResolver().mapTsTypeToDescriptor(params.get(isArray ? 0 : params.size() - 1));
                } catch (Swc4jByteCodeCompilerException e) {
                    return ConstantJavaType.LJAVA_LANG_OBJECT; // The type argument is erased, so any object is fine
                }
            }
        }
        return ConstantJavaType.LJAVA_LANG_OBJECT;
    }

    private static void generateArrayPattern(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstArrayPat arrayPat,
            String defaultType,
            Swc4jAstVarDeclKind kind) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        CompilationContext context = compiler.getMemory().getCompilationContext();
        String elementType = extractElementType(compiler, arrayPat.getTypeAnn(), true, defaultType);
        code.checkcast(cp.addClass(ConstantJavaType.JAVA_UTIL_LIST));
        int listSlot = context.getLocalVariableTable().allocateTemporary(ConstantJavaType.LJAVA_UTIL_LIST);
        code.astore(listSlot);
        int index = 0;
        for (Optional<ISwc4jAstPat> optionalPat : arrayPat.getElems()) {
            if (optionalPat.isPresent()) {
                ISwc4jAstPat pat = optionalPat.get();
                code.aload(listSlot);
                CodeGeneratorUtils.loadInt(code, classWriter, index);
                if (pat instanceof Swc4jAstRestPat restPat) {
                    code.invokestatic(cp.addMethodRef(
                            ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_ARRAYLIST_API_UTILS,
                            "rest", "(Ljava/util/List;I)Ljava/util/ArrayList;"));
                    generateRest(compiler, code, classWriter, restPat, ConstantJavaType.LJAVA_UTIL_ARRAYLIST, kind);
                } else {
                    // An absent element is null, so its default value applies
                    code.invokestatic(cp.addMethodRef(
                            ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_ARRAYLIST_API_UTILS,
                            "elementAt", "(Ljava/util/List;I)Ljava/lang/Object;"));
                    generateElement(compiler, code, classWriter, pat, elementType, kind);
                }
            }
            index++;
        }
    }

    private static void generateDefaultValue(
            ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, ISwc4jAstExpr defaultExpr)
            throws Swc4jByteCodeCompilerException {
        code.dup();
        List<Integer> presentBranches = List.of(code.getCurrentOffset());
        code.ifnonnull(0);
        code.pop();
        compiler.getExpressionProcessor().generateValue(
                code, classWriter, defaultExpr, ConstantJavaType.LJAVA_LANG_OBJECT);
        CodeGeneratorUtils.patchBranches(code, presentBranches);
    }

    private static void generateElement(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstPat pat,
            String elementType,
            Swc4jAstVarDeclKind kind) throws Swc4jByteCodeCompilerException {
        if (pat instanceof Swc4jAstAssignPat assignPat) {
            generateDefaultValue(compiler, code, classWriter, assignPat.getRight());
            generateElement(compiler, code, classWriter, assignPat.getLeft(), elementType, kind);
        } else if (pat instanceof Swc4jAstArrayPat arrayPat) {
            generateArrayPattern(compiler, code, classWriter, arrayPat, elementType, kind);
        } else if (pat instanceof Swc4jAstObjectPat objectPat) {
            generateObjectPattern(compiler, code, classWriter, objectPat, elementType, kind);
        } else if (pat instanceof Swc4jAstBindingIdent bindingIdent) {
            String type = bindingIdent.getTypeAnn().isPresent()
                    ? compiler.getTypeResolver().mapTsTypeToDescriptor(bindingIdent.getTypeAnn().get().getTypeAnn())
                    : elementType;
            convertToElementType(compiler, code, classWriter, pat, type);
            store(compiler, code, classWriter, bindingIdent, type, kind);
        } else {
            throw new Swc4jByteCodeCompilerException(
                    compiler.getMemory().getScopedSourceCode().getSourceCode(), pat,
                    "Unsupported element type in destructuring: " + pat.getClass().getSimpleName());
        }
    }

    /**
     * Take the value on the stack apart.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param pat         the array pattern or the object pattern
     * @param kind        the kind of the variables to declare, or null to assign existing variables
     * @throws Swc4jByteCodeCompilerException if the pattern is not supported
     */
    public static void generateExtraction(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstPat pat,
            Swc4jAstVarDeclKind kind) throws Swc4jByteCodeCompilerException {
        generateElement(compiler, code, classWriter, pat, ConstantJavaType.LJAVA_LANG_OBJECT, kind);
    }

    private static void generateObjectPattern(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstObjectPat objectPat,
            String defaultType,
            Swc4jAstVarDeclKind kind) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        CompilationContext context = compiler.getMemory().getCompilationContext();
        String elementType = extractElementType(compiler, objectPat.getTypeAnn(), false, defaultType);
        code.checkcast(cp.addClass(ConstantJavaType.JAVA_UTIL_MAP));
        int mapSlot = context.getLocalVariableTable().allocateTemporary(ConstantJavaType.LJAVA_UTIL_MAP);
        code.astore(mapSlot);
        List<String> extractedKeys = new ArrayList<>();
        for (ISwc4jAstObjectPatProp prop : objectPat.getProps()) {
            if (prop instanceof Swc4jAstRestPat restPat) {
                // The rest is a copy of the map without the extracted keys
                code.newInstance(cp.addClass(ConstantJavaType.JAVA_UTIL_LINKEDHASHMAP));
                code.dup();
                code.aload(mapSlot);
                code.invokespecial(cp.addMethodRef(ConstantJavaType.JAVA_UTIL_LINKEDHASHMAP,
                        ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.LJAVA_UTIL_MAP__V));
                for (String key : extractedKeys) {
                    code.dup();
                    code.ldc(cp.addString(key));
                    code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_UTIL_LINKEDHASHMAP,
                            ConstantJavaMethod.METHOD_REMOVE, ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT));
                    code.pop();
                }
                generateRest(compiler, code, classWriter, restPat, ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP, kind);
                continue;
            }
            String key;
            ISwc4jAstPat pat;
            Optional<ISwc4jAstExpr> defaultExpr = Optional.empty();
            if (prop instanceof Swc4jAstAssignPatProp assignPatProp) {
                pat = assignPatProp.getKey();
                key = assignPatProp.getKey().getId().getSym();
                defaultExpr = assignPatProp.getValue();
            } else if (prop instanceof Swc4jAstKeyValuePatProp keyValuePatProp) {
                pat = keyValuePatProp.getValue();
                key = AstUtils.extractPropertyName(keyValuePatProp.getKey());
            } else {
                throw new Swc4jByteCodeCompilerException(
                        compiler.getMemory().getScopedSourceCode().getSourceCode(), prop,
                        "Unsupported property type in destructuring: " + prop.getClass().getSimpleName());
            }
            extractedKeys.add(key);
            code.aload(mapSlot);
            code.ldc(cp.addString(key));
            code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_MAP,
                    ConstantJavaMethod.METHOD_GET, ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT), 2);
            if (defaultExpr.isPresent()) {
                generateDefaultValue(compiler, code, classWriter, defaultExpr.get());
            }
            generateElement(compiler, code, classWriter, pat, elementType, kind);
        }
    }

    private static void generateRest(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstRestPat restPat,
            String restType,
            Swc4jAstVarDeclKind kind) throws Swc4jByteCodeCompilerException {
        if (!(restPat.getArg() instanceof Swc4jAstBindingIdent bindingIdent)) {
            throw new Swc4jByteCodeCompilerException(
                    compiler.getMemory().getScopedSourceCode().getSourceCode(), restPat,
                    "Rest pattern argument must be a binding identifier");
        }
        store(compiler, code, classWriter, bindingIdent, restType, kind);
    }

    private static void store(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstBindingIdent bindingIdent,
            String type,
            Swc4jAstVarDeclKind kind) throws Swc4jByteCodeCompilerException {
        String name = bindingIdent.getId().getSym();
        if (kind == null) {
            VariableUtils.storeVariable(compiler, code, classWriter, bindingIdent, name, type);
            return;
        }
        LocalVariable localVariable = compiler.getVariableAnalyzer().declareVariable(
                bindingIdent, type, kind != Swc4jAstVarDeclKind.Const);
        VariableUtils.storeInitialValue(code, classWriter, localVariable);
    }
}
