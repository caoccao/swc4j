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

import com.caoccao.swc4j.ast.interfaces.ISwc4jAstTsType;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTsInterfaceDecl;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsArrayType;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsExprWithTypeArgs;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsParenthesizedType;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParam;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParamInstantiation;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeRef;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Writes the generic signatures that reflection reads. The JVM itself only uses the erased types.
 */
public final class GenericSignatureUtils {
    private GenericSignatureUtils() {
    }

    private static String getBoundSignature(
            ByteCodeCompiler compiler, Swc4jAstTsTypeParam typeParam, Map<String, String> typeVariables)
            throws Swc4jByteCodeCompilerException {
        if (typeParam.getConstraint().isEmpty()) {
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        ISwc4jAstTsType constraint = typeParam.getConstraint().get();
        String descriptor = compiler.getTypeResolver().mapTsTypeToDescriptor(constraint);
        if (ConstantJavaType.ABBR_VOID.equals(descriptor)) {
            throw getException(compiler, constraint,
                    "The constraint of the type parameter " + typeParam.getName().getSym() + " cannot be void");
        }
        String signature = getTypeSignature(compiler, constraint, typeVariables);
        // The first bound is a class, which is empty if there is only an interface
        boolean isInterface = signature.startsWith("L") && TypeConversionUtils.isObjectDescriptor(descriptor)
                && ClassHierarchyUtils.isInterface(compiler, TypeConversionUtils.descriptorToInternalName(descriptor));
        return (isInterface ? ":" : "") + signature;
    }

    private static String getClassSignature(
            ByteCodeCompiler compiler,
            JavaTypeInfo typeInfo,
            List<ISwc4jAstTsType> typeArgs,
            Map<String, String> typeVariables)
            throws Swc4jByteCodeCompilerException {
        StringBuilder signature = new StringBuilder("L").append(typeInfo.getInternalName());
        if (!typeArgs.isEmpty()) {
            Map<String, String> arguments = new HashMap<>();
            signature.append('<');
            for (ISwc4jAstTsType typeArg : typeArgs) {
                String argument = getTypeSignature(compiler, typeArg, typeVariables);
                if (arguments.size() < typeInfo.getTypeParams().size()) {
                    arguments.put(typeInfo.getTypeParams().get(arguments.size()).getName().getSym(), argument);
                }
                signature.append(argument);
            }
            for (int i = typeArgs.size(); i < typeInfo.getTypeParams().size(); i++) {
                // A default can use the type parameters before it
                Swc4jAstTsTypeParam typeParam = typeInfo.getTypeParams().get(i);
                String argument = getTypeSignature(compiler, typeParam.getDefault().get(), arguments);
                arguments.put(typeParam.getName().getSym(), argument);
                signature.append(argument);
            }
            signature.append('>');
        }
        return signature.append(';').toString();
    }

    private static Swc4jByteCodeCompilerException getException(
            ByteCodeCompiler compiler, ISwc4jAstTsType tsType, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), tsType, message);
    }

    /**
     * Get the signature of an interface. The bounds and the type arguments are the types that the compiler uses, so
     * reflection finds a class for each of them.
     *
     * @param compiler      the compiler
     * @param interfaceDecl the interface
     * @param typeInfo      the type info of the interface
     * @return the signature or null if neither the interface nor its parents have type arguments
     * @throws Swc4jByteCodeCompilerException if a type cannot be a bound or a type argument
     */
    public static String getInterfaceSignature(
            ByteCodeCompiler compiler, Swc4jAstTsInterfaceDecl interfaceDecl, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        List<Swc4jAstTsTypeParam> typeParams = typeInfo.getTypeParams();
        if (typeParams.isEmpty() && interfaceDecl.getExtends().stream().allMatch(
                extendsExpr -> extendsExpr.getTypeArgs().isEmpty())) {
            return null;
        }
        Map<String, String> typeVariables = new HashMap<>();
        typeParams.forEach(typeParam -> typeVariables.put(
                typeParam.getName().getSym(), "T" + typeParam.getName().getSym() + ";"));
        StringBuilder signature = new StringBuilder(typeParams.isEmpty() ? "" : "<");
        for (Swc4jAstTsTypeParam typeParam : typeParams) {
            signature.append(typeParam.getName().getSym()).append(':');
            signature.append(getBoundSignature(compiler, typeParam, typeVariables));
        }
        signature.append(typeParams.isEmpty() ? "" : ">").append(ConstantJavaType.LJAVA_LANG_OBJECT);
        for (JavaTypeInfo parentTypeInfo : typeInfo.getParentTypeInfos()) {
            for (Swc4jAstTsExprWithTypeArgs extendsExpr : interfaceDecl.getExtends()) {
                String name = AstUtils.extractQualifiedName(extendsExpr.getExpr());
                if (compiler.getTypeResolver().resolveClass(extendsExpr, name).getInternalName()
                        .equals(parentTypeInfo.getInternalName())) {
                    signature.append(getClassSignature(compiler, parentTypeInfo, extendsExpr.getTypeArgs()
                            .map(Swc4jAstTsTypeParamInstantiation::getParams).orElse(List.of()), typeVariables));
                    break;
                }
            }
        }
        return signature.toString();
    }

    /**
     * Get the signature of a type argument, which is always a reference type.
     */
    private static String getTypeSignature(
            ByteCodeCompiler compiler, ISwc4jAstTsType tsType, Map<String, String> typeVariables)
            throws Swc4jByteCodeCompilerException {
        if (tsType instanceof Swc4jAstTsArrayType array) {
            String component = compiler.getTypeResolver().mapTsTypeToDescriptor(array.getElemType());
            return "[" + (TypeConversionUtils.isPrimitiveType(component) ? component
                    : getTypeSignature(compiler, array.getElemType(), typeVariables));
        }
        if (tsType instanceof Swc4jAstTsParenthesizedType parenthesizedType) {
            return getTypeSignature(compiler, parenthesizedType.getTypeAnn(), typeVariables);
        }
        String name = tsType instanceof Swc4jAstTsTypeRef typeRef
                ? AstUtils.extractQualifiedName(typeRef.getTypeName()) : null;
        if (name != null && typeVariables.containsKey(name)) {
            return typeVariables.get(name);
        }
        String descriptor = compiler.getTypeResolver().mapTsTypeToDescriptor(tsType);
        if (ConstantJavaType.ABBR_VOID.equals(descriptor)) {
            return ConstantJavaType.LJAVA_LANG_VOID;
        }
        List<ISwc4jAstTsType> typeArgs = tsType instanceof Swc4jAstTsTypeRef typeRef
                ? typeRef.getTypeParams().map(Swc4jAstTsTypeParamInstantiation::getParams).orElse(List.of()) : List.of();
        if (typeArgs.isEmpty() || !TypeConversionUtils.isObjectDescriptor(descriptor)) {
            return TypeConversionUtils.getWrapperType(descriptor);
        }
        String internalName = TypeConversionUtils.descriptorToInternalName(descriptor);
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName);
        JavaTypeInfo namedTypeInfo = compiler.getTypeResolver().resolveClass(name);
        if (namedTypeInfo == null || !namedTypeInfo.getInternalName().equals(internalName)) {
            // An alias has other type parameters than the class that it stands for, but the arguments of a list and a
            // record are the ones of the Java class
            boolean isCollection = ConstantJavaType.TYPE_ALIAS_ARRAY.equals(name) && typeArgs.size() == 1
                    || ConstantJavaType.TYPE_ALIAS_RECORD.equals(name) && typeArgs.size() == 2;
            if (!isCollection) {
                return descriptor;
            }
            namedTypeInfo = new JavaTypeInfo(internalName, "", internalName);
        }
        typeInfo = typeInfo != null ? typeInfo : namedTypeInfo;
        HeritageUtils.checkTypeArguments(compiler, tsType, typeInfo, typeArgs);
        if (typeInfo.isDeclaredInTypeScript() && !typeInfo.isInterface()) {
            // The class file of a class does not contain its type parameters
            return descriptor;
        }
        return getClassSignature(compiler, typeInfo, typeArgs, typeVariables);
    }
}
