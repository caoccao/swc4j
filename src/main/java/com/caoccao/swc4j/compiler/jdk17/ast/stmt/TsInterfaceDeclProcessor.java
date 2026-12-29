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

package com.caoccao.swc4j.compiler.jdk17.ast.stmt;

import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstTsType;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTsInterfaceDecl;
import com.caoccao.swc4j.ast.ts.*;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;

/**
 * Generates JVM bytecode for TypeScript interface declarations.
 * Converts TypeScript interfaces to Java interfaces with abstract getter/setter methods.
 */
public final class TsInterfaceDeclProcessor extends BaseAstProcessor<Swc4jAstTsInterfaceDecl> {
    /**
     * ACC_PUBLIC | ACC_INTERFACE | ACC_ABSTRACT
     */
    private static final int INTERFACE_ACCESS_FLAGS = 0x0001 | 0x0200 | 0x0400;

    /**
     * ACC_PUBLIC | ACC_ABSTRACT
     */
    private static final int METHOD_ACCESS_FLAGS = 0x0001 | 0x0400;

    /**
     * Instantiates a new Ts interface decl processor.
     *
     * @param compiler the compiler
     */
    public TsInterfaceDeclProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    /**
     * Builds a generic class signature for Java bytecode.
     * For example: {@code <T:Ljava/lang/Object;>Ljava/lang/Object;} or
     * {@code <T:Ljava/lang/Number;>Ljava/lang/Object;}
     *
     * @param typeParams         the type parameter declaration
     * @param extendedInterfaces the extended interfaces
     * @return the generic class signature, or null if no type parameters
     */
    private String buildClassSignature(Swc4jAstTsTypeParamDecl typeParams, String[] extendedInterfaces) {
        if (typeParams == null || typeParams.getParams().isEmpty()) {
            return null;
        }

        StringBuilder signature = new StringBuilder("<");
        for (Swc4jAstTsTypeParam param : typeParams.getParams()) {
            String paramName = param.getName().getSym();
            signature.append(paramName);
            signature.append(":");

            // Handle constraint (extends)
            if (param.getConstraint().isPresent()) {
                String constraintSignature = mapTsTypeToSignature(param.getConstraint().get());
                signature.append(constraintSignature);
            } else {
                signature.append(ConstantJavaType.LJAVA_LANG_OBJECT);
            }
        }
        signature.append(">");

        // Add superclass (always Object for interfaces)
        signature.append(ConstantJavaType.LJAVA_LANG_OBJECT);

        // Add extended interfaces with their signatures
        for (String iface : extendedInterfaces) {
            signature.append("L").append(iface).append(";");
        }

        return signature.toString();
    }

    @Override
    public void generate(CodeBuilder code, ClassWriter classWriter, Swc4jAstTsInterfaceDecl tsInterfaceDecl, ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        String currentPackage = compiler.getMemory().getScopedPackage().getCurrentPackage();
        String interfaceName = tsInterfaceDecl.getId().getSym();
        String fullClassName = currentPackage.isEmpty() ? interfaceName : currentPackage + "." + interfaceName;
        String internalClassName = fullClassName.replace('.', '/');
        // Skip ambient declarations
        if (tsInterfaceDecl.isDeclare()) {
            return;
        }

        // Collect extended interfaces
        String[] extendedInterfaces = processExtends(tsInterfaceDecl.getExtends());

        // Create ClassWriter with java/lang/Object as superclass (interfaces always extend Object)
        classWriter = new ClassWriter(internalClassName, ConstantJavaType.JAVA_LANG_OBJECT, extendedInterfaces);

        // Set interface flags: ACC_PUBLIC | ACC_INTERFACE | ACC_ABSTRACT
        classWriter.setAccessFlags(INTERFACE_ACCESS_FLAGS);

        // Build and set class signature for generic interfaces
        if (tsInterfaceDecl.getTypeParams().isPresent()) {
            String classSignature = buildClassSignature(tsInterfaceDecl.getTypeParams().get(), extendedInterfaces);
            if (classSignature != null) {
                classWriter.setClassSignature(classSignature);
            }
        }

        // The collector knows the methods of the members already
        JavaTypeInfo typeInfo =
                compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalClassName);
        for (List<MethodInfo> methodInfos : typeInfo.getMethods().values()) {
            for (MethodInfo methodInfo : methodInfos) {
                classWriter.addMethod(
                        METHOD_ACCESS_FLAGS, methodInfo.methodName(), methodInfo.descriptor(), null, 0, 0);
            }
        }

        try {
            byte[] bytecode = classWriter.toByteArray();
            if (bytecode != null) {  // null means ambient declaration
                compiler.getMemory().getByteCodeMap().put(fullClassName, bytecode);
            }
        } catch (IOException e) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), tsInterfaceDecl, "Failed to generate bytecode for interface", e);
        }
    }

    /**
     * Maps a TypeScript type to a Java generic signature for use in class signature bounds.
     * For example, maps 'number' to 'Ljava/lang/Number;' or a type parameter 'T' to 'TT;'.
     * <p>
     * Uses the type alias registry and java type registry for name resolution instead of
     * hardcoded mappings.
     *
     * @param type the TypeScript type
     * @return the Java generic signature (always a reference type for bounds)
     */
    private String mapTsTypeToSignature(ISwc4jAstTsType type) {
        if (type instanceof Swc4jAstTsTypeRef typeRef) {
            var typeName = typeRef.getTypeName();
            if (typeName instanceof Swc4jAstIdent ident) {
                String name = ident.getSym();
                return mapTypeNameToSignature(name);
            } else if (typeName instanceof Swc4jAstTsQualifiedName) {
                // Handle qualified names like com.example.MyClass
                String qualifiedName = AstUtils.extractQualifiedName(typeRef.getTypeName());
                if (qualifiedName != null) {
                    return "L" + qualifiedName.replace('.', '/') + ";";
                }
            }
        } else if (type instanceof Swc4jAstTsKeywordType keywordType) {
            // For generic bounds, keyword types must be mapped to their boxed/wrapper types
            // since type bounds in Java must be reference types
            return mapTypeNameToSignature(keywordType.getKind().getName());
        }
        return ConstantJavaType.LJAVA_LANG_OBJECT;
    }

    /**
     * Maps a type name to a Java generic signature using the registries.
     *
     * @param typeName the type name to map
     * @return the Java generic signature (always a reference type)
     */
    private String mapTypeNameToSignature(String typeName) {
        // First, try to resolve using the type alias registry
        String resolvedType = compiler.getMemory().getScopedTypeAliasRegistry().resolve(typeName);
        if (resolvedType == null) {
            resolvedType = typeName;
        }

        // Try to look up in the java type registry
        var javaTypeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolve(resolvedType);
        if (javaTypeInfo != null) {
            return "L" + javaTypeInfo.getInternalName() + ";";
        }

        // Fall back to treating as a class name - use resolved name with package handling
        return "L" + resolvedType.replace('.', '/') + ";";
    }

    /**
     * Processes the extends clause and returns the internal names of extended interfaces.
     *
     * @param extendsList the list of extended interfaces
     * @return array of internal interface names
     */
    private String[] processExtends(List<Swc4jAstTsExprWithTypeArgs> extendsList) {
        if (extendsList == null || extendsList.isEmpty()) {
            return new String[0];
        }

        List<String> interfaceNames = new ArrayList<>();
        for (Swc4jAstTsExprWithTypeArgs extendsExpr : extendsList) {
            String qualifiedName = AstUtils.extractQualifiedName(extendsExpr.getExpr());
            if (qualifiedName != null) {
                // Try to resolve from type alias registry
                String resolvedName = compiler.getMemory().getScopedTypeAliasRegistry().resolve(qualifiedName);
                if (resolvedName != null) {
                    qualifiedName = resolvedName;
                }
                interfaceNames.add(qualifiedName.replace('.', '/'));
            }
        }
        return interfaceNames.toArray(new String[0]);
    }
}
